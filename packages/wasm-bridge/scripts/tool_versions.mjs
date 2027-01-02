/**
 * The check of the build tools (design §2.9.3, RSK-078): with a `wasm-bindgen` program of another
 * version than `Cargo.lock` names, `wasm-pack` would download the right one, so the build stops
 * before anything is built.
 */

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import { fileURLToPath } from "node:url";

/**
 * Reads the version of the `wasm-bindgen` crate that the workspace is locked to.
 *
 * @param {URL} lockFile - The workspace's `Cargo.lock`.
 * @returns {string} The locked version.
 * @throws {Error} When the lock file names no `wasm-bindgen`.
 */
export function lockedWasmBindgenVersion(lockFile) {
  const lockText = fs.readFileSync(lockFile, "utf8");
  const lockedPackage = /^name = "wasm-bindgen"\r?\nversion = "([^"]+)"$/m.exec(lockText);
  if (lockedPackage === null) {
    throw new Error(`${fileURLToPath(lockFile)} names no wasm-bindgen package`);
  }
  return lockedPackage[1];
}

/** The longest `wasm-bindgen --version` may take; the program answers at once. */
const VERSION_LIMIT_MILLISECONDS = 30_000;

/**
 * Asks the `wasm-bindgen` program on the path for its version.
 *
 * @returns {string | null} The version, or `null` when the program is missing or prints none.
 * @throws {Error} When the program does not answer within 30 seconds; that is no missing
 *   program, so installing it again would not help.
 */
export function installedWasmBindgenVersion() {
  const program = spawnSync("wasm-bindgen", ["--version"], {
    encoding: "utf8",
    timeout: VERSION_LIMIT_MILLISECONDS
  });
  if (program.error?.code === "ETIMEDOUT") {
    throw new Error("wasm-bindgen --version did not answer within 30 seconds. Nothing was built.");
  }
  const printedVersion = /^wasm-bindgen (\S+)/.exec(program.stdout ?? "");
  return program.status === 0 && printedVersion !== null ? printedVersion[1] : null;
}

/**
 * Compares the installed `wasm-bindgen` program with `Cargo.lock`.
 *
 * @param {URL} lockFile - The workspace's `Cargo.lock`.
 * @throws {Error} When the versions differ or the program is missing; that message names both
 *   versions and the command that installs the right one. Also when the lock file cannot be read
 *   or names no `wasm-bindgen`, and when the program does not answer in time; those messages
 *   name the cause only.
 */
export function assertWasmBindgenMatchesLock(lockFile) {
  const lockedVersion = lockedWasmBindgenVersion(lockFile);
  const installedVersion = installedWasmBindgenVersion();
  if (installedVersion !== lockedVersion) {
    throw new Error(
      `the installed wasm-bindgen is ${installedVersion ?? "missing"}, but Cargo.lock names ` +
        `${lockedVersion}. Nothing was built. Install the locked version with: ` +
        `cargo install wasm-bindgen-cli --version ${lockedVersion} --locked`
    );
  }
}
