/** The build script refuses tools of another version (design §2.9.3, RSK-078). */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTemporaryDirectory } from "../../llm-orchestrator/tests/test_env_helpers.js";

const BUILD_SCRIPT = fileURLToPath(new URL("../scripts/build.mjs", import.meta.url));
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

/** Runs the build script with another `wasm-bindgen` and a `wasm-pack` that builds nothing. */
function buildWithOtherVersion(directoryPath) {
  const packMarker = path.join(directoryPath, "wasm-pack-was-run");
  writeProgram(directoryPath, "wasm-bindgen", `echo "wasm-bindgen ${OTHER_VERSION}"`);
  writeProgram(
    directoryPath,
    "wasm-pack",
    `[ "$1" = "--version" ] && echo "wasm-pack 0.15.2" && exit 0\ntouch "${packMarker}"\nexit 1`
  );
  const build = spawnSync(process.execPath, [BUILD_SCRIPT], {
    encoding: "utf8",
    env: { ...process.env, PATH: `${directoryPath}${path.delimiter}${process.env.PATH}` }
  });
  return { build, hasPacked: fs.existsSync(packMarker) };
}

/** RSK-078: with another version `wasm-pack` would download the right one. */
describe("the build script with another wasm-bindgen than Cargo.lock names", () => {
  /** A developer learns from the message which version to install. */
  test("fails before it builds anything and names both versions", () => {
    const temporary = createTemporaryDirectory("other-wasm-bindgen");
    try {
      const { build, hasPacked } = buildWithOtherVersion(temporary.directoryPath);
      assert.notEqual(build.status, 0);
      assert.ok(build.stderr.includes(OTHER_VERSION), build.stderr);
      assert.ok(build.stderr.includes(lockedVersion()), build.stderr);
      assert.equal(hasPacked, false);
    } finally {
      temporary.cleanup();
    }
  });
});
