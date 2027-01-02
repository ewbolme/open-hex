/** The three map reads of G-3: nothing held, everything held, and right after one order. */

import { jsonBytes, measure } from "./measures.js";

/** Reads the render data of one side of the live match, holding `held`. */
function readMap(instance, sideId, held) {
  const request = {
    source: "live",
    viewer: { kind: "side", side_id: sideId },
    held_chunks: held.chunks,
    ...(held.epoch === null ? {} : { held_epoch: held.epoch })
  };
  return measure(() => instance.getRenderData(request));
}

/** Notes the time and the size of one read against the limits of G-3. */
function noteRead(report, label, read, limits) {
  report.figure("G-3", `${label}, time`, read.milliseconds, limits.milliseconds, "ms");
  report.figure("G-3", `${label}, size`, jsonBytes(read.result) / 1000, limits.kilobytes, "kB");
}

/** Lists what a caller holds after a read of the whole map. */
function heldAfter(renderData) {
  const chunks = renderData.chunks.map(({ chunk_id, chunk_revision }) => ({ chunk_id, chunk_revision }));
  return { epoch: renderData.view_epoch, chunks };
}

/**
 * Reads the whole map of one side twice: first with nothing held, then with every chunk held.
 *
 * @param instance - A `WasmBridgeInstance` with a live match.
 * @param {string} sideId - A local side.
 * @param report - The report that gets the figures of G-3.
 * @returns What the caller holds afterward, for `readAfterOrder`.
 */
export function readWholeMapTwice(instance, sideId, report) {
  const first = readMap(instance, sideId, { epoch: null, chunks: [] });
  noteRead(report, "whole map, nothing held", first, { milliseconds: 250, kilobytes: 12_000 });
  report.note("chunks of the whole map", first.result.chunks.length);
  const held = heldAfter(first.result);
  const second = readMap(instance, sideId, held);
  noteRead(report, "whole map, every chunk held", second, { milliseconds: 60, kilobytes: 200 });
  report.check("the second read receives no unchanged chunk", second.result.chunks.length === 0);
  return held;
}

/**
 * Reads the whole map right after one applied order, holding the chunks from before it.
 *
 * @param instance - A `WasmBridgeInstance` with a live match.
 * @param {string} sideId - A local side.
 * @param held - What `readWholeMapTwice` returned.
 * @param report - The report that gets the figures of G-3.
 */
export function readAfterOrder(instance, sideId, held, report) {
  const read = readMap(instance, sideId, held);
  noteRead(report, "whole map right after an order", read, { milliseconds: 80, kilobytes: 400 });
  const changedChunks = read.result.chunks.length;
  report.check(
    "the read after an order receives only changed chunks",
    changedChunks > 0 && changedChunks < held.chunks.length,
    `${changedChunks} of ${held.chunks.length} chunks`
  );
}
