/** Saving the live match and loading the file again (G-6). */

import { stateHash } from "./envelope.js";
import { measure } from "./measures.js";

/**
 * Saves the live match and loads the file into the same instance.
 *
 * @param instance - A `WasmBridgeInstance` with a live match.
 * @param {string[]} localSides - The local sides of the match.
 * @param {string} moment - When in the game this is, for the report.
 * @param report - The report that gets the figures of G-6 and the checks.
 * @returns {Uint8Array} The save file.
 */
export function saveAndLoad(instance, localSides, moment, report) {
  const hashAtSave = stateHash(instance);
  const saved = measure(() => instance.saveMatch());
  const { has_draft: hasDraft } = instance.inspectSave(saved.result);
  const loaded = measure(() => instance.loadMatch(saved.result, { local_sides: localSides }));
  report.figure("G-6", `saveMatch ${moment}`, saved.milliseconds, 3000, "ms");
  report.figure("G-6", `loadMatch ${moment}`, loaded.milliseconds, 3000, "ms");
  report.note(`save file ${moment}`, `${Math.round(saved.result.length / 1000)} kB, draft: ${hasDraft}`);
  const { state_hash_matches: hashMatches, draft_steps_dropped: stepsDropped } = loaded.result;
  report.check(
    `the match loaded ${moment} has the hash of the save and lost no order`,
    hashMatches && stepsDropped === 0 && stateHash(instance) === hashAtSave
  );
  return saved.result;
}
