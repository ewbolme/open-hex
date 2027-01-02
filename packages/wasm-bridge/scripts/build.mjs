/**
 * The build of `@open-hex/wasm-bridge` (design §2.9.3): checks the tools, builds the crate with
 * `wasm-pack` for Node and for the web, makes a factory of each glue module and compiles the
 * wrappers. Run it with `pnpm --filter "@open-hex/wasm-bridge..." run build`.
 */

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { nodeFactorySource, webFactorySource } from "./glue_factory.mjs";
import { assertWasmBindgenMatchesLock } from "./tool_versions.mjs";

/** The directory of this package. */
const PACKAGE_ROOT = new URL("../", import.meta.url);
/** The workspace's lock file, which names the version of `wasm-bindgen`. */
const LOCK_FILE = new URL("../../Cargo.lock", PACKAGE_ROOT);
/** The crate that `wasm-pack` builds. */
const CRATE_DIRECTORY = fileURLToPath(new URL("../../crates/wasm_bridge", PACKAGE_ROOT));

/** The two outputs of `wasm-pack`, each with the function that makes its factory. */
const TARGETS = [
  { target: "nodejs", toFactorySource: nodeFactorySource },
  { target: "web", toFactorySource: webFactorySource }
];

/** Runs one build tool from the package directory and stops the build when it fails. */
function runTool(program, programArguments) {
  const tool = spawnSync(program, programArguments, {
    cwd: fileURLToPath(PACKAGE_ROOT),
    stdio: "inherit"
  });
  if (tool.status !== 0) {
    const reason = tool.error?.message ?? `exit code ${tool.status}`;
    throw new Error(`${program} ${programArguments.join(" ")} failed: ${reason}`);
  }
}

/** Builds the crate for one target without downloads and without `wasm-opt`. */
function buildModule(outputDirectory, target) {
  runTool("wasm-pack", [
    ...["build", "--release", "--target", target, "--mode", "no-install", "--no-opt", "--no-pack"],
    ...["--out-dir", fileURLToPath(outputDirectory), "--out-name", "wasm_bridge"],
    ...[CRATE_DIRECTORY, "--", "--locked"]
  ]);
}

/** Writes the factory module beside the glue code it is made of. */
function writeGlueFactory(outputDirectory, toFactorySource) {
  const glueText = fs.readFileSync(new URL("wasm_bridge.js", outputDirectory), "utf8");
  fs.writeFileSync(new URL("wasm_bridge_factory.js", outputDirectory), toFactorySource(glueText));
}

/** Builds everything under `dist/`. */
function buildPackage() {
  assertWasmBindgenMatchesLock(LOCK_FILE);
  for (const { target, toFactorySource } of TARGETS) {
    const outputDirectory = new URL(`dist/${target}/`, PACKAGE_ROOT);
    buildModule(outputDirectory, target);
    writeGlueFactory(outputDirectory, toFactorySource);
  }
  runTool("tsc", ["-p", "tsconfig.json"]);
}

try {
  buildPackage();
} catch (failure) {
  console.error(`@open-hex/wasm-bridge build: ${failure.message}`);
  process.exitCode = 1;
}
