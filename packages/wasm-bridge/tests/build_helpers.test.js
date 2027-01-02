/**
 * The guards of the build helpers (design §2.2.1, §2.9.3): generated glue code of another shape and
 * a lock file without `wasm-bindgen` stop the build.
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { pathToFileURL } from "node:url";
import { createTemporaryDirectory } from "../../llm-orchestrator/tests/test_env_helpers.js";
import { nodeFactorySource, webFactorySource } from "../scripts/glue_factory.mjs";
import { lockedWasmBindgenVersion } from "../scripts/tool_versions.mjs";

/** The class that both factories look for. */
const EXPORTS_CLASS = "class WasmBridgeExports {\n}\n";

/** How the glue code for Node reads the `.wasm` file beside it. */
const NODE_FILE_READ =
  "const wasmPath = `${__dirname}/wasm_bridge_bg.wasm`;\n" +
  "const wasmBytes = require('fs').readFileSync(wasmPath);\n";

/** How the glue code for the web ends. */
const WEB_FINAL_EXPORT = "export { initSync, __wbg_init as default };\n";

/** Glue texts that each break one guard, with the message of that guard. */
const UNEXPECTED_GLUE = [
  {
    problem: "Node glue that reads no file",
    buildFactory: nodeFactorySource,
    glueText: EXPORTS_CLASS,
    message: /it does not read the \.wasm file beside it/
  },
  {
    problem: "Node glue with a require left",
    buildFactory: nodeFactorySource,
    glueText: `${NODE_FILE_READ}const util = require('util');\n${EXPORTS_CLASS}`,
    message: /it needs CommonJS/
  },
  {
    problem: "Node glue without the class",
    buildFactory: nodeFactorySource,
    glueText: NODE_FILE_READ,
    message: /it has no class WasmBridgeExports/
  },
  {
    problem: "web glue without the final export",
    buildFactory: webFactorySource,
    glueText: `export ${EXPORTS_CLASS}`,
    message: /its last export statement is missing/
  },
  {
    problem: "web glue with an import left",
    buildFactory: webFactorySource,
    glueText: `import { log } from './snippet.js';\nexport ${EXPORTS_CLASS}${WEB_FINAL_EXPORT}`,
    message: /an import or export statement is left/
  },
  {
    problem: "web glue without the class",
    buildFactory: webFactorySource,
    glueText: WEB_FINAL_EXPORT,
    message: /it has no class WasmBridgeExports/
  }
];

/** Design §2.2.1: the transform is written for one shape of the generated code. */
describe("the glue factory", () => {
  /** One row per guard. */
  test("refuses glue code of another shape and names the problem", async (table) => {
    for (const { problem, buildFactory, glueText, message } of UNEXPECTED_GLUE) {
      await table.test(problem, () => {
        assert.throws(() => buildFactory(glueText), message);
      });
    }
  });
});

/** RSK-078: the build compares the installed tool with the locked version. */
describe("the locked version of wasm-bindgen", () => {
  /** The lock file names only a crate whose name begins the same. */
  test("is refused when the lock file has no wasm-bindgen entry", () => {
    const temporary = createTemporaryDirectory("lock-without-wasm-bindgen");
    try {
      const lockPath = path.join(temporary.directoryPath, "Cargo.lock");
      fs.writeFileSync(lockPath, '[[package]]\nname = "wasm-bindgen-shared"\nversion = "0.2.100"\n');
      assert.throws(
        () => lockedWasmBindgenVersion(pathToFileURL(lockPath)),
        /names no wasm-bindgen package/
      );
    } finally {
      temporary.cleanup();
    }
  });
});
