/** `createSharedRestore`: one restore for each dead instance (design §2.9.4). */

import type { WasmBridgeInstance } from "./bridge_types.js";

/**
 * Creates the function that restores the client's match after a trap, for the client's own
 * recovery and for the `restoreSession` callback that it gives the orchestrator.
 *
 * @param obtainInstance - Resolves to the current live instance, making one when there is none.
 * @param restoreMatch - The client's function that loads the kept save into an instance.
 * @returns A function without parameters. Each call takes the current instance and runs
 *   `restoreMatch` on it, unless that generation is restored already or is being restored: the
 *   call then gets that restore's result. A failed restore rejects for its callers, and the next
 *   call runs again.
 */
export function createSharedRestore<Report>(
  obtainInstance: () => Promise<WasmBridgeInstance>,
  restoreMatch: (instance: WasmBridgeInstance) => Report | Promise<Report>
): () => Promise<Report> {
  let restoredGeneration: number | null = null;
  let restoreOfThatGeneration: Promise<Report> | null = null;

  return async function restoreOnce(): Promise<Report> {
    const instance = await obtainInstance();
    if (restoredGeneration === instance.generation && restoreOfThatGeneration !== null) {
      return await restoreOfThatGeneration;
    }
    const restore = (async () => await restoreMatch(instance))();
    restoredGeneration = instance.generation;
    restoreOfThatGeneration = restore;
    try {
      return await restore;
    } catch (failure) {
      if (restoreOfThatGeneration === restore) {
        restoredGeneration = null;
        restoreOfThatGeneration = null;
      }
      throw failure;
    }
  };
}
