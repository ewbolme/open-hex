/** `package.json` and the import rules of the shipped files (design §2.9.3). */

import assert from "node:assert/strict";
import fs from "node:fs";
import { describe, test } from "node:test";

const PACKAGE_ROOT = new URL("../", import.meta.url);
const manifest = JSON.parse(fs.readFileSync(new URL("package.json", PACKAGE_ROOT), "utf8"));

/** Finds what a built file imports or re-exports, in code as in declarations. */
const IMPORT_SPECIFIER = /(?:\bfrom\s*|\bimport\s*\(?\s*)["']([^"']+)["']/g;

/** Returns the file that a relative import of `importingFile` means, a declaration for a declaration. */
function resolveImport(specifier, importingFile) {
  const isDeclaration = importingFile.pathname.endsWith(".d.ts");
  return new URL(isDeclaration ? specifier.replace(/\.js$/, ".d.ts") : specifier, importingFile);
}

/** Lists the packages that a built file needs, with those of every file it reaches. */
function importedPackages(entryFile) {
  const packages = new Set();
  const waitingFiles = [entryFile];
  const visitedFiles = new Set();
  while (waitingFiles.length > 0) {
    const file = waitingFiles.pop();
    if (visitedFiles.has(file.href)) {
      continue;
    }
    visitedFiles.add(file.href);
    for (const [, specifier] of fs.readFileSync(file, "utf8").matchAll(IMPORT_SPECIFIER)) {
      if (specifier.startsWith(".")) {
        waitingFiles.push(resolveImport(specifier, file));
      } else {
        packages.add(specifier);
      }
    }
  }
  return packages;
}

/** Design §2.9.3, the table of exports. */
describe("the exports of the package", () => {
  /** The order matters: a tool takes the first condition that fits. */
  test("are the main entry for types, Node and the web, and the fallback policy", () => {
    assert.deepEqual(Object.keys(manifest.exports), [".", "./fallback-policy"]);
    assert.deepEqual(Object.keys(manifest.exports["."]), ["types", "node", "default"]);
    assert.equal(manifest.exports["."].node, "./dist/index_node.js");
    assert.equal(manifest.exports["."].default, "./dist/index_web.js");
    assert.deepEqual(Object.keys(manifest.exports["./fallback-policy"]), ["types", "default"]);
    assert.equal(manifest.exports["./fallback-policy"].default, "./dist/fallback_policy.js");
  });

  /** RSK-039: the wrapper entries are the only public way in. */
  test("keep the generated glue code private", async () => {
    await assert.rejects(import("@open-hex/wasm-bridge/dist/nodejs/wasm_bridge.js"), {
      code: "ERR_PACKAGE_PATH_NOT_EXPORTED"
    });
  });
});

/** RSK-090: neither package needs the other at run time. */
describe("the dependencies of the package", () => {
  /** The orchestrator is there for types and tests only. */
  test("are the protocol types, with the orchestrator as an optional peer", () => {
    const orchestrator = "@open-hex/llm-orchestrator";
    assert.deepEqual(manifest.dependencies, { "@open-hex/protocol-types": "workspace:*" });
    assert.deepEqual(Object.keys(manifest.peerDependencies), [orchestrator]);
    assert.equal(manifest.peerDependenciesMeta[orchestrator].optional, true);
    assert.equal(manifest.devDependencies[orchestrator], "workspace:*");
  });

  const protocolTypes = "@open-hex/protocol-types";
  const shippedEntries = [
    { file: manifest.exports["."].default, allowed: [protocolTypes] },
    { file: manifest.exports["."].types, allowed: [protocolTypes] },
    { file: manifest.exports["./fallback-policy"].default, allowed: [protocolTypes] },
    {
      file: manifest.exports["./fallback-policy"].types,
      allowed: [protocolTypes, "@open-hex/llm-orchestrator"]
    }
  ];

  for (const { file, allowed } of shippedEntries) {
    /** Nothing from `node:` runs in a page, and nothing of the orchestrator is shipped. */
    test(`are all that ${file} imports`, () => {
      const unexpected = importedPackages(new URL(file, PACKAGE_ROOT)).difference(new Set(allowed));
      assert.deepEqual([...unexpected], []);
    });
  }
});
