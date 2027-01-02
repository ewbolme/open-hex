/**
 * The story of G-1 in Node (design §4.3.3): plays it on a scenario pack through the built
 * package, prints the figures of G-2 to G-8, and keeps the scenario archive and the save of the
 * finished game for the browser trial.
 *
 * Usage: node --expose-gc trials/node_story.mjs <scenario directory> <output directory>
 * Exit code: 0 when every check held and every figure is within its limit, otherwise 1; 2 for
 * wrong arguments.
 */

import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { packScenarioDirToOpenHexBytes } from "@open-hex/llm-orchestrator/node";
import { initWasm } from "@open-hex/wasm-bridge";
import { loadNodeRawModule } from "../dist/node_loader.js";
import { createBridgeRuntime } from "../dist/runtime.js";
import { playLongStory } from "./story/long_story.js";
import { cyclesOfFreshInstances } from "./story/memory_cycles.js";
import { createReport, verdictLine } from "./story/report.js";
import { playShortStory } from "./story/short_story.js";
import { checkWrapper } from "./story/wrapper_checks.js";

/** The `.wasm` file of the package's own build for Node. */
const BUILT_MODULE = fileURLToPath(new URL("../dist/nodejs/wasm_bridge_bg.wasm", import.meta.url));

/** Collects garbage and returns the resident memory of this process in bytes. */
function residentBytesAfterCollection() {
  globalThis.gc();
  return process.memoryUsage().rss;
}

/** Copies the built module into `outputDirectory`; names that copy and a file that is not there. */
function moduleAddressesIn(outputDirectory) {
  const movedCopy = join(outputDirectory, "moved_wasm_bridge_bg.wasm");
  copyFileSync(BUILT_MODULE, movedCopy);
  return { movedCopy, noModule: join(outputDirectory, "no_such_module.wasm") };
}

/** Packs the scenario directory into an `.openhex` archive. */
async function packScenario(scenarioDirectory) {
  const packed = await packScenarioDirToOpenHexBytes(scenarioDirectory);
  if (!packed.ok) {
    throw new Error(`the scenario could not be packed: ${packed.error.message}`);
  }
  return packed.value;
}

/** Plays every part of the story and returns the report. */
async function playStory(scenarioDirectory, outputDirectory) {
  const report = createReport("Story of G-1 in Node");
  const archive = await packScenario(scenarioDirectory);
  const finishedSave = await playLongStory(initWasm, archive, Number.MAX_SAFE_INTEGER, report);
  mkdirSync(outputDirectory, { recursive: true });
  writeFileSync(join(outputDirectory, "scenario.openhex"), archive);
  writeFileSync(join(outputDirectory, "finished_game.save"), finishedSave);
  await cyclesOfFreshInstances(initWasm, archive, residentBytesAfterCollection, report);
  await playShortStory(initWasm, { archive, finishedSave }, report);
  const bridge = { createBridgeRuntime, loadRawModule: loadNodeRawModule };
  await checkWrapper(bridge, archive, moduleAddressesIn(outputDirectory), report);
  return report;
}

const [scenarioDirectory, outputDirectory] = process.argv.slice(2);
if (scenarioDirectory === undefined || outputDirectory === undefined || globalThis.gc === undefined) {
  console.error("usage: node --expose-gc trials/node_story.mjs <scenario directory> <output directory>");
  process.exitCode = 2;
} else {
  const report = await playStory(scenarioDirectory, outputDirectory);
  console.log([...report.lines, verdictLine(report)].join("\n"));
  process.exitCode = report.failedChecks === 0 && report.figuresOverLimit === 0 ? 0 : 1;
}
