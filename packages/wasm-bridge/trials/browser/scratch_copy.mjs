/**
 * Makes the scratch copy that the trial server serves (design §4.3.3): the trial code, the built
 * package and its one dependency, the scenario archive and the finished save.
 */

import { cpSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** The package directory `packages/wasm-bridge`. */
const PACKAGE_DIRECTORY = fileURLToPath(new URL("../../", import.meta.url));
/** The one bare import of the built package, and where the copy finds that package. */
const BARE_IMPORT = '"@open-hex/protocol-types"';
const COPIED_IMPORT = '"../../protocol-types/dist/index.js"';

/**
 * Points the bare import of the copied package at the copied dependency. A page could use an
 * import map for this, but a worker cannot.
 */
function resolveBareImport(distDirectory) {
  for (const fileName of readdirSync(distDirectory).filter((name) => name.endsWith(".js"))) {
    const filePath = join(distDirectory, fileName);
    const source = readFileSync(filePath, "utf8");
    if (source.includes(BARE_IMPORT)) {
      writeFileSync(filePath, source.replaceAll(BARE_IMPORT, COPIED_IMPORT));
    }
  }
}

/**
 * Fills `scratchDirectory` with everything the browser trial loads.
 *
 * @param {string} storyOutputDirectory - The output directory of `node_story.mjs`, which holds
 *   `scenario.openhex` and `finished_game.save`.
 * @param {string} scratchDirectory - The directory to serve; it is created when missing.
 * @throws Error when a source is missing, for example because the package is not built.
 */
export function makeScratchCopy(storyOutputDirectory, scratchDirectory) {
  const copiedPackage = join(scratchDirectory, "wasm-bridge");
  const files = join(scratchDirectory, "files");
  mkdirSync(join(files, "moved"), { recursive: true });
  for (const part of ["dist", "trials"]) {
    cpSync(join(PACKAGE_DIRECTORY, part), join(copiedPackage, part), { recursive: true });
  }
  cpSync(
    join(PACKAGE_DIRECTORY, "..", "protocol-types", "dist"),
    join(scratchDirectory, "protocol-types", "dist"),
    { recursive: true }
  );
  resolveBareImport(join(copiedPackage, "dist"));
  for (const fileName of ["scenario.openhex", "finished_game.save"]) {
    cpSync(join(storyOutputDirectory, fileName), join(files, fileName));
  }
  const builtModule = join(copiedPackage, "dist", "web", "wasm_bridge_bg.wasm");
  cpSync(builtModule, join(files, "moved", "wasm_bridge_bg.wasm"));
  writeFileSync(join(files, "moved", "not_a_module.wasm"), "This file is no WebAssembly module.\n");
}
