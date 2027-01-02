/**
 * Serves the browser trial (design §4.3.3) from a scratch copy on 127.0.0.1.
 *
 * Usage: node trials/browser/serve.mjs <output directory of node_story.mjs> <scratch directory>
 * It prints the address of the trial page and its own process identifier, and runs until that
 * process is stopped. Delete the scratch directory afterward.
 */

import { resolve } from "node:path";
import { makeScratchCopy } from "./scratch_copy.mjs";
import { serveDirectory } from "./static_server.mjs";

const [storyOutputDirectory, scratchDirectory] = process.argv.slice(2);
if (storyOutputDirectory === undefined || scratchDirectory === undefined) {
  console.error("usage: node trials/browser/serve.mjs <story output directory> <scratch directory>");
  process.exitCode = 2;
} else {
  makeScratchCopy(resolve(storyOutputDirectory), resolve(scratchDirectory));
  const { port } = await serveDirectory(resolve(scratchDirectory));
  console.log(`trial page: http://127.0.0.1:${port}/wasm-bridge/trials/browser/index.html`);
  console.log(`stop with: kill ${process.pid}`);
}
