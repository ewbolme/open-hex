/**
 * What the page and the worker of the browser trial share: the files they fetch, and one run of
 * the stories against the web wrapper.
 */

import { initWasm } from "../../dist/index_web.js";
import { createBridgeRuntime } from "../../dist/runtime.js";
import { loadWebRawModule } from "../../dist/web_loader.js";
import { playLongStory } from "../story/long_story.js";
import { createReport, verdictLine } from "../story/report.js";
import { playShortStory } from "../story/short_story.js";
import { checkWrapper } from "../story/wrapper_checks.js";

/** Where the server keeps the files of the trial that are not code. */
const FILES_ADDRESS = new URL("../../../files/", import.meta.url);
/**
 * A second copy of the module, and a file that is served as a module but is none. A missing file
 * fails in the same way, but the browser then writes the failed request to the console, and the
 * trial must end with an empty console.
 */
const WASM_ADDRESSES = {
  movedCopy: new URL("moved/wasm_bridge_bg.wasm", FILES_ADDRESS),
  noModule: new URL("moved/not_a_module.wasm", FILES_ADDRESS)
};
/** Turns of the replay that the worker steps through; the Node story steps through all. */
const REPLAY_STEPS_IN_THE_WORKER = 12;

/** Fetches one file of the trial as bytes. */
async function fetchBytes(fileName) {
  const response = await fetch(new URL(fileName, FILES_ADDRESS));
  if (!response.ok) {
    throw new Error(`${fileName} answered ${response.status}`);
  }
  return new Uint8Array(await response.arrayBuffer());
}

/**
 * Runs the trial in the current JavaScript context.
 *
 * @param {string} title - The first line of the report.
 * @param {boolean} playsWholeGame - Whether to play the long story too, as the worker does.
 * @param {(lines: string[]) => void} showLines - Receives the report so far after each part.
 * @returns {Promise<string>} The verdict line.
 */
export async function runTrial(title, playsWholeGame, showLines) {
  const report = createReport(title);
  try {
    const files = {
      archive: await fetchBytes("scenario.openhex"),
      finishedSave: await fetchBytes("finished_game.save")
    };
    await playShortStory(initWasm, files, report);
    showLines(report.lines);
    const bridge = { createBridgeRuntime, loadRawModule: loadWebRawModule };
    await checkWrapper(bridge, files.archive, WASM_ADDRESSES, report);
    showLines(report.lines);
    if (playsWholeGame) {
      await playLongStory(initWasm, files.archive, REPLAY_STEPS_IN_THE_WORKER, report);
    }
  } catch (thrown) {
    report.check("the trial ran to its end", false, String(thrown?.stack ?? thrown));
  }
  const verdict = verdictLine(report);
  showLines([...report.lines, verdict]);
  return verdict;
}
