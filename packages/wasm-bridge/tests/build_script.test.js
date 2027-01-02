/** The build command of the package refuses tools of another version (design §2.9.3, RSK-078). */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTemporaryDirectory } from "../../llm-orchestrator/tests/test_env_helpers.js";

const PACKAGE_ROOT = fileURLToPath(new URL("../", import.meta.url));
const LOCK_FILE = new URL("../../../Cargo.lock", import.meta.url);

/** A version that `wasm-bindgen` has never had. */
const OTHER_VERSION = "0.0.1";

/** Reads the version of `wasm-bindgen` that the workspace is locked to. */
function lockedVersion() {
  const lockText = fs.readFileSync(LOCK_FILE, "utf8");
  return /^name = "wasm-bindgen"\nversion = "([^"]+)"$/m.exec(lockText)[1];
}

/** Puts a program that runs `shellCommands` into `directoryPath`. */
function writeProgram(directoryPath, programName, shellCommands) {
  fs.writeFileSync(path.join(directoryPath, programName), `#!/bin/sh\n${shellCommands}\n`, {
    mode: 0o755
  });
}

/** Runs the package's build command with another `wasm-bindgen` and builders that build nothing. */
function buildWithOtherVersion(directoryPath) {
  const builtMarker = path.join(directoryPath, "a-builder-was-run");
  const pretendToBuild = `touch "${builtMarker}"\nexit 1`;
  writeProgram(directoryPath, "wasm-bindgen", `echo "wasm-bindgen ${OTHER_VERSION}"`);
  writeProgram(
    directoryPath,
    "wasm-pack",
    `[ "$1" = "--version" ] && echo "wasm-pack 0.15.2" && exit 0\n${pretendToBuild}`
  );
  // The real compiler would rewrite `dist/` under the tests that run at the same time.
  writeProgram(directoryPath, "tsc", pretendToBuild);
  const manifest = JSON.parse(fs.readFileSync(path.join(PACKAGE_ROOT, "package.json"), "utf8"));
  const build = spawnSync(manifest.scripts.build, {
    cwd: PACKAGE_ROOT,
    encoding: "utf8",
    env: { ...process.env, PATH: `${directoryPath}${path.delimiter}${process.env.PATH}` },
    shell: true
  });
  return {
    exitCode: build.status,
    output: build.stdout + build.stderr,
    hasBuilt: fs.existsSync(builtMarker)
  };
}

/** RSK-078: with another version `wasm-pack` would download the right one. */
describe("the build command with another wasm-bindgen than Cargo.lock names", () => {
  /** A developer learns from the message which version to install. */
  test("fails before it builds anything and names both versions", () => {
    const temporary = createTemporaryDirectory("other-wasm-bindgen");
    try {
      const { exitCode, output, hasBuilt } = buildWithOtherVersion(temporary.directoryPath);
      assert.notEqual(exitCode, 0);
      assert.ok(output.includes(OTHER_VERSION), `the output names no ${OTHER_VERSION}: ${output}`);
      assert.ok(output.includes(lockedVersion()), `the output names no locked version: ${output}`);
      assert.equal(hasBuilt, false);
    } finally {
      temporary.cleanup();
    }
  });
});
