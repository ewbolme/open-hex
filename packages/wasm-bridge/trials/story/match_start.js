/** Start of every story: the scenario is loaded and a match is started with all sides local (G-2). */

import { measure } from "./measures.js";

/** Seed of the trial matches; the seed of the recorded three-round game. */
const MATCH_SEED = "0000000000000793";

/**
 * Loads the scenario and starts a match in which every playable side is played on this host.
 *
 * @param instance - A `WasmBridgeInstance`.
 * @param {Uint8Array} archive - The `.openhex` archive of the scenario.
 * @param report - The report; `null` to leave the two figures of G-2 out.
 * @returns {string[]} The local sides of the match.
 */
export function startMatchOnScenario(instance, archive, report = null) {
  const loaded = measure(() => instance.loadScenario(archive));
  const localSides = loaded.result.sides
    .filter((side) => side.playable_side !== null)
    .map((side) => side.side_id);
  const started = measure(() =>
    instance.startMatch({ match_seed: MATCH_SEED, local_sides: localSides })
  );
  report?.figure("G-2", "loadScenario", loaded.milliseconds, 1000, "ms");
  report?.figure("G-2", "startMatch", started.milliseconds, 500, "ms");
  return localSides;
}
