/**
 * The build of `@open-hex/wasm-bridge` (design §2.9.3): checks the tools, builds the crate with
 * `wasm-pack` for Node and for the web, makes a factory of each glue module and compiles the
 * wrappers. Run it with `pnpm --filter "@open-hex/wasm-bridge..." run build`.
 */

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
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

/**
 * The script file of the TypeScript compiler. Node runs it directly: a `tsc` program on the path
 * is a batch file on Windows, which cannot be started without a shell.
 */
const TYPESCRIPT_COMPILER = createRequire(import.meta.url).resolve("typescript/bin/tsc");

/** The longest a release build of the crate may take, far above a build from an empty cache. */
const WASM_PACK_LIMIT_MILLISECONDS = 60 * 60 * 1000;
/** The longest the TypeScript compiler may take. */
const TYPESCRIPT_LIMIT_MILLISECONDS = 10 * 60 * 1000;

/**
 * Runs one build tool from the package directory and stops the build when it fails or does not
 * end within `limitMilliseconds`. A tool that is stopped for its time may leave compilers of
 * its own running until they finish their current step. `toolName` is what the messages call it.
 */
function runTool(toolName, program, programArguments, limitMilliseconds) {
  const tool = spawnSync(program, programArguments, {
    cwd: fileURLToPath(PACKAGE_ROOT),
    stdio: "inherit",
    timeout: limitMilliseconds
  });
  if (tool.error?.code === "ETIMEDOUT") {
    const minutes = Math.round(limitMilliseconds / 60_000);
    throw new Error(`${toolName} did not end within ${minutes} minutes and was stopped`);
  }
  if (tool.status !== 0) {
    const reason = tool.error?.message ?? `exit code ${tool.status}`;
    throw new Error(`${toolName} failed: ${reason}`);
  }
}

/** Builds the crate for one target without downloads and without `wasm-opt`. */
function buildModule(outputDirectory, target) {
  const buildArguments = [
    ...["build", "--release", "--target", target, "--mode", "no-install", "--no-opt", "--no-pack"],
    ...["--out-dir", fileURLToPath(outputDirectory), "--out-name", "wasm_bridge"],
    ...[CRATE_DIRECTORY, "--", "--locked"]
  ];
  runTool(`wasm-pack for ${target}`, "wasm-pack", buildArguments, WASM_PACK_LIMIT_MILLISECONDS);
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
  const compilerArguments = [TYPESCRIPT_COMPILER, "-p", "tsconfig.json"];
  runTool("tsc", process.execPath, compilerArguments, TYPESCRIPT_LIMIT_MILLISECONDS);
}

try {
  buildPackage();
} catch (failure) {
  console.error(`@open-hex/wasm-bridge build: ${failure.message}`);
  process.exitCode = 1;
}
