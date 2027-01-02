/**
 * The check of the build tools (design §2.9.3, RSK-078): with a `wasm-bindgen` program of another
 * version than `Cargo.lock` names, `wasm-pack` would download the right one, so the build stops
 * before anything is built.
 */

import { spawnSync } from "node:child_process";
import fs from "node:fs";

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
    throw new Error(`${lockFile.pathname} names no wasm-bindgen package`);
  }
  return lockedPackage[1];
}

/**
 * Asks the `wasm-bindgen` program on the path for its version.
 *
 * @returns {string | null} The version, or `null` when the program is missing or prints none.
 */
export function installedWasmBindgenVersion() {
  const program = spawnSync("wasm-bindgen", ["--version"], { encoding: "utf8" });
  const printedVersion = /^wasm-bindgen (\S+)/.exec(program.stdout ?? "");
  return program.status === 0 && printedVersion !== null ? printedVersion[1] : null;
}

/**
 * Compares the installed `wasm-bindgen` program with `Cargo.lock`.
 *
 * @param {URL} lockFile - The workspace's `Cargo.lock`.
 * @throws {Error} When the versions differ or the program is missing; the message names both
 *   versions and the command that installs the right one.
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
