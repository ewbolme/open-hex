/**
 * Unit tests for static INV-7 browser-safety and dependency-isolation linting in
 * `scripts/lint.mjs`, covering source lexing, runtime/network/import evasion patterns,
 * filesystem completeness, manifest validation, and side-effect-free exports
 * (`CODE-016`, `CODE-017`, `CODE-018`, `CODE-019`, `CODE-020`; `INV-7`).
 */

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";

const TESTS_DIRECTORY = path.dirname(fileURLToPath(import.meta.url));
const PACKAGE_ROOT = path.resolve(TESTS_DIRECTORY, "..");
const LINT_SCRIPT_PATH = path.join(PACKAGE_ROOT, "scripts/lint.mjs");

const CLEAN_PACKAGE_MANIFEST = JSON.stringify(
  {
    name: "@open-hex/temp-hygiene-check",
    version: "0.1.0",
    private: true,
    type: "module",
    dependencies: { "@open-hex/protocol-types": "workspace:*" }
  },
  null,
  2
);

/** Dynamically imports `scripts/lint.mjs` so test collection succeeds even before import-guarding. */
async function loadLintModule() {
  return import("../scripts/lint.mjs");
}

/** Creates an isolated temporary package layout, invokes `runCheck`, and removes the directory afterward. */
function withTemporaryPackage(layout, runCheck) {
  const packageDirectory = fs.mkdtempSync(path.join(os.tmpdir(), "open-hex-lint-test-"));
  try {
    fs.writeFileSync(
      path.join(packageDirectory, "package.json"),
      layout.manifestText ?? CLEAN_PACKAGE_MANIFEST,
      "utf8"
    );
    for (const directoryRelativePath of layout.emptyDirectories ?? []) {
      fs.mkdirSync(path.join(packageDirectory, directoryRelativePath), { recursive: true });
    }
    for (const [relativePath, fileContents] of Object.entries(layout.files ?? {})) {
      const targetPath = path.join(packageDirectory, relativePath);
      fs.mkdirSync(path.dirname(targetPath), { recursive: true });
      fs.writeFileSync(targetPath, fileContents, "utf8");
    }
    return runCheck(packageDirectory);
  } finally {
    fs.rmSync(packageDirectory, { recursive: true, force: true });
  }
}

/** Tests INV-7 static hygiene linter exports, CLI execution, lexing, patterns, filesystem, and manifest rules. */
describe("INV-7: Static browser-safety and dependency-isolation linter (CODE-016–CODE-020)", () => {
  /** Verifies live package passes CLI exit 0 and `lintPackage` cleanly while module import emits zero side effects. */
  it("exports lintPackage cleanly on the live package, exits 0 via CLI, and avoids import side effects (CODE-020)", async () => {
    const importStdout = execFileSync(
      process.execPath,
      ["--input-type=module", "-e", "await import('./scripts/lint.mjs')"],
      { cwd: PACKAGE_ROOT, encoding: "utf8" }
    );
    assert.equal(importStdout.trim(), "");

    const cliStdout = execFileSync(process.execPath, [LINT_SCRIPT_PATH], {
      cwd: PACKAGE_ROOT,
      encoding: "utf8"
    });
    assert.ok(cliStdout.includes("Lint passed"));

    const lintModule = await loadLintModule();
    assert.equal(typeof lintModule.lintPackage, "function");
    const liveReport = lintModule.lintPackage(PACKAGE_ROOT);
    assert.deepEqual(liveReport, { ok: true, violations: [] });
  });

  /** Verifies lexer scans template interpolations, regex literals, comment-fused tokens, and Unicode line breaks. */
  it("scans template interpolations, regex literals, comment-fused tokens, and Unicode line separators (CODE-016)", async () => {
    const lintModule = await loadLintModule();
    assert.equal(typeof lintModule.scanSourceForForbiddenUsage, "function");

    const lexingCases = [
      {
        label: "template interpolation calling eval",
        sourceCode: "const interpolated = `${eval(\"1+1\")}`;",
        expectViolation: true
      },
      {
        label: "nested template literal mentioning eval strictly as prose",
        sourceCode: "const hintText = `Hint: ${flag ? `avoid eval(sourceCode)` : \"\"}`;",
        expectViolation: false
      },
      {
        label: "regex containing quote characters followed by fetch",
        sourceCode: "const quotePattern = /[\"']/g; fetch(targetUrl);",
        expectViolation: true
      },
      {
        label: "regex containing quote characters without forbidden calls",
        sourceCode: "const quotePattern = /[\"']/g; const matched = inputText.match(quotePattern);",
        expectViolation: false
      },
      {
        label: "regex containing slash-star followed by eval",
        sourceCode: "const slashPattern = /[/*]/; eval(sourceCode);",
        expectViolation: true
      },
      {
        label: "comment-fused new Function invocation",
        sourceCode: "const constructed = new/*comment*/Function(\"return 1\");",
        expectViolation: true
      },
      {
        label: "Unicode line separator terminating single-line comment before eval",
        sourceCode: "// note\u2028eval(sourceCode);",
        expectViolation: true
      }
    ];

    for (const lexingCase of lexingCases) {
      const violations = lintModule.scanSourceForForbiddenUsage(lexingCase.sourceCode, "src/sample.ts");
      assert.ok(Array.isArray(violations), `Expected array of violations for ${lexingCase.label}`);
      assert.equal(
        violations.length > 0,
        lexingCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${lexingCase.label}`
      );
    }
  });

  /** Verifies indirect eval, global Function, Node imports, and Web network APIs fail while clean neighbors pass. */
  it("catches indirect eval, global Function, bare Node imports, and Web network APIs while allowing clean neighbors (CODE-017)", async () => {
    const lintModule = await loadLintModule();
    assert.equal(typeof lintModule.scanSourceForForbiddenUsage, "function");

    const runtimePatternCases = [
      { label: "globalThis.Function call", sourceCode: "globalThis.Function(\"return 1\");", expectViolation: true },
      { label: "new globalThis.Function call", sourceCode: "new globalThis.Function(\"return 1\");", expectViolation: true },
      { label: "comma-operator indirect eval", sourceCode: "(0, eval)(sourceCode);", expectViolation: true },
      { label: "optional-chained eval", sourceCode: "eval?.(sourceCode);", expectViolation: true },
      { label: "side-effect node:fs import", sourceCode: "import \"node:fs\";", expectViolation: true },
      { label: "compact from node:fs import", sourceCode: "import fileSystem from\"node:fs\";", expectViolation: true },
      { label: "template-literal dynamic node:fs import", sourceCode: "import(`node:fs`);", expectViolation: true },
      { label: "bare Node crypto import", sourceCode: "import cryptoModule from \"crypto\";", expectViolation: true },
      { label: "XMLHttpRequest construction", sourceCode: "const request = new XMLHttpRequest();", expectViolation: true },
      { label: "WebSocket construction", sourceCode: "const socket = new WebSocket(endpointUrl);", expectViolation: true },
      { label: "navigator.sendBeacon call", sourceCode: "navigator.sendBeacon(endpointUrl, requestBody);", expectViolation: true },
      { label: "string literal mentioning node:fs import", sourceCode: "const notice = 'Avoid import(\"node:fs\")';", expectViolation: false },
      { label: "ordinary member call cache.fetch", sourceCode: "const cachedEntry = cache.fetch(cacheKey);", expectViolation: false }
    ];

    for (const patternCase of runtimePatternCases) {
      const violations = lintModule.scanSourceForForbiddenUsage(patternCase.sourceCode, "src/sample.ts");
      assert.ok(Array.isArray(violations), `Expected array of violations for ${patternCase.label}`);
      assert.equal(
        violations.length > 0,
        patternCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${patternCase.label}`
      );
    }
  });

  /** Verifies lintPackage fails closed on missing or empty dist/ and scans .cts and uppercase .TS files. */
  it("fails closed on missing or empty dist/ and scans .cts and uppercase .TS source files (CODE-018)", async () => {
    const lintModule = await loadLintModule();
    assert.equal(typeof lintModule.lintPackage, "function");

    const filesystemCases = [
      {
        label: "missing dist directory",
        layout: { files: { "src/index.ts": "export const ready = true;\n" } },
        expectOk: false
      },
      {
        label: "empty dist directory",
        layout: {
          emptyDirectories: ["dist"],
          files: { "src/index.ts": "export const ready = true;\n" }
        },
        expectOk: false
      },
      {
        label: "forbidden eval inside .cts file",
        layout: {
          files: {
            "src/index.ts": "export const ready = true;\n",
            "src/legacy.cts": "eval(sourceCode);\n",
            "dist/index.js": "export const ready = true;\n"
          }
        },
        expectOk: false
      },
      {
        label: "forbidden eval inside uppercase .TS file",
        layout: {
          files: {
            "src/index.ts": "export const ready = true;\n",
            "src/FORBIDDEN.TS": "eval(sourceCode);\n",
            "dist/index.js": "export const ready = true;\n"
          }
        },
        expectOk: false
      },
      {
        label: "clean package with src and dist artifacts",
        layout: {
          files: {
            "src/index.ts": "export const ready = true;\n",
            "dist/index.js": "export const ready = true;\n"
          }
        },
        expectOk: true
      }
    ];

    for (const filesystemCase of filesystemCases) {
      const report = withTemporaryPackage(filesystemCase.layout, (packageDirectory) =>
        lintModule.lintPackage(packageDirectory)
      );
      assert.equal(report.ok, filesystemCase.expectOk, `Unexpected ok status for ${filesystemCase.label}`);
      assert.equal(
        report.violations.length === 0,
        filesystemCase.expectOk,
        `Unexpected violations for ${filesystemCase.label}`
      );
    }
  });

  /** Verifies validatePackageManifest rejects forbidden dependency sections and non-object dependencies. */
  it("rejects peerDependencies, bundledDependencies, bundleDependencies, and array dependencies while accepting valid manifests (CODE-019)", async () => {
    const lintModule = await loadLintModule();
    assert.equal(typeof lintModule.validatePackageManifest, "function");

    const manifestCases = [
      {
        label: "non-empty peerDependencies",
        manifest: {
          dependencies: { "@open-hex/protocol-types": "workspace:*" },
          peerDependencies: { typescript: "^5.0.0" }
        },
        expectViolation: true
      },
      {
        label: "non-empty bundledDependencies",
        manifest: {
          dependencies: { "@open-hex/protocol-types": "workspace:*" },
          bundledDependencies: ["forbidden-package"]
        },
        expectViolation: true
      },
      {
        label: "non-empty bundleDependencies",
        manifest: {
          dependencies: { "@open-hex/protocol-types": "workspace:*" },
          bundleDependencies: ["forbidden-package"]
        },
        expectViolation: true
      },
      {
        label: "array dependencies field",
        manifest: { dependencies: [] },
        expectViolation: true
      },
      {
        label: "valid minimal manifest",
        manifest: { dependencies: { "@open-hex/protocol-types": "workspace:*" } },
        expectViolation: false
      },
      {
        label: "valid manifest with empty optional dependency fields",
        manifest: {
          dependencies: { "@open-hex/protocol-types": "workspace:*" },
          peerDependencies: {},
          bundledDependencies: [],
          bundleDependencies: []
        },
        expectViolation: false
      }
    ];

    for (const manifestCase of manifestCases) {
      const violations = lintModule.validatePackageManifest(manifestCase.manifest);
      assert.ok(Array.isArray(violations), `Expected array of violations for ${manifestCase.label}`);
      assert.equal(
        violations.length > 0,
        manifestCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${manifestCase.label}`
      );
    }
  });
});

/** Tests Step 5.3 Iteration 2 regressions for import traversal evasion, runtime evasion patterns, and remaining lint.mjs branches (INV-7; CODE-010, CODE-011, CODE-012). */
describe("Step 5.3 Iteration 2 regressions: Import traversal, runtime evasions, and full linter branch coverage (CODE-010–CODE-012)", () => {
  /** Verifies relative parent escapes, protocol-types traversal, and backslash specifiers fail while valid imports pass. */
  it("rejects escaping relative imports, protocol-types path traversal, and backslash specifiers while allowing clean imports (CODE-010)", async () => {
    const lintModule = await loadLintModule();
    const specifierCases = [
      { label: "parent escape into scripts", sourceCode: 'import "../scripts/lint.mjs";', expectViolation: true },
      { label: "nested relative traversal escape", sourceCode: 'import "./../../other.js";', expectViolation: true },
      { label: "protocol-types parent traversal", sourceCode: 'import "@open-hex/protocol-types/../other";', expectViolation: true },
      { label: "protocol-types backslash specifier", sourceCode: 'import "@open-hex/protocol-types\\\\bad";', expectViolation: true },
      { label: "clean local relative import", sourceCode: 'import "./results.js";', expectViolation: false },
      {
        label: "clean protocol-types schema subpath import",
        sourceCode: 'import "@open-hex/protocol-types/schemas/TurnAction.schema.json";',
        expectViolation: false
      }
    ];

    for (const specifierCase of specifierCases) {
      const violations = lintModule.scanSourceForForbiddenUsage(
        specifierCase.sourceCode,
        "src/sample.ts"
      );
      assert.equal(
        violations.length > 0,
        specifierCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${specifierCase.label}`
      );
    }
  });

  /** Verifies indirect constructor, nested/assignment/default destructuring, global aliasing, Buffer, node triple-slash, and timers fail. */
  it("rejects indirect constructor, global destructuring variants, global aliasing, Buffer, node references, and timers (CODE-011)", async () => {
    const lintModule = await loadLintModule();
    const evasionCases = [
      {
        label: "indirect constructor variable invocation",
        sourceCode: 'const C = (() => {}).constructor; C("return 1")();',
        expectViolation: true
      },
      {
        label: "constructor accessed through Function.prototype.call",
        sourceCode: '(() => {}).constructor.call(null, "return 1")();',
        expectViolation: true
      },
      {
        label: "tagged template constructor invocation",
        sourceCode: "(() => {}).constructor`return 1`();",
        expectViolation: true
      },
      {
        label: "nested destructuring from globalThis",
        sourceCode: "const { navigator: { sendBeacon: send } } = globalThis;",
        expectViolation: true
      },
      {
        label: "assignment destructuring from globalThis",
        sourceCode: "let run; ({ eval: run } = globalThis);",
        expectViolation: true
      },
      {
        label: "parameter default destructuring from globalThis",
        sourceCode: "function probe({ fetch: net } = globalThis) { return net(url); }",
        expectViolation: true
      },
      {
        label: "globalThis aliasing",
        sourceCode: "const host = globalThis;",
        expectViolation: true
      },
      {
        label: "Node Buffer usage",
        sourceCode: 'Buffer.from("x");',
        expectViolation: true
      },
      {
        label: "triple-slash Node types reference",
        sourceCode: '/// <reference types="node" />\nexport const ready = true;',
        expectViolation: true
      },
      {
        label: "function-callback setTimeout timer",
        sourceCode: "setTimeout(callback, 10);",
        expectViolation: true
      },
      {
        label: "clean pure array join helper",
        sourceCode: 'export const summary = ["alpha", "beta"].join(":");',
        expectViolation: false
      },
      {
        label: "clean method call named fetch",
        sourceCode: 'export const cachedEntry = cacheStore.fetch("key");',
        expectViolation: false
      }
    ];

    for (const evasionCase of evasionCases) {
      const violations = lintModule.scanSourceForForbiddenUsage(
        evasionCase.sourceCode,
        "src/sample.ts"
      );
      assert.equal(
        violations.length > 0,
        evasionCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${evasionCase.label}`
      );
    }
  });

  /** Verifies remaining AST branches in scanSourceForForbiddenUsage reject export-star, require, import types, brackets, getBuiltinModule, and string timers. */
  it("covers export-star, CommonJS require, type import, global bracket access, getBuiltinModule, and string timer AST branches (CODE-012)", async () => {
    const lintModule = await loadLintModule();
    const astBranchCases = [
      { label: "export-star from node:fs", sourceCode: 'export * from "node:fs";', expectViolation: true },
      { label: "CommonJS import-equals require", sourceCode: 'import moduleHandle = require("node:fs");', expectViolation: true },
      { label: "type import from node:fs", sourceCode: 'type FileHandle = import("node:fs").FileHandle;', expectViolation: true },
      { label: "bracket access on globalThis", sourceCode: 'const networkCall = globalThis["fetch"];', expectViolation: true },
      { label: "process.getBuiltinModule access", sourceCode: 'const builtin = process.getBuiltinModule("fs");', expectViolation: true },
      { label: "string-argument setTimeout", sourceCode: 'setTimeout("alert(1)", 0);', expectViolation: true },
      { label: "clean local type import", sourceCode: 'export type ResultAlias = import("./results.js").PromptMemoryResult;', expectViolation: false }
    ];

    for (const astCase of astBranchCases) {
      const violations = lintModule.scanSourceForForbiddenUsage(astCase.sourceCode, "src/sample.ts");
      assert.equal(
        violations.length > 0,
        astCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${astCase.label}`
      );
    }
  });

  /** Verifies filesystem, dist, and manifest branches in lintPackage fail closed while a clean package passes. */
  it("covers dist-only declarations, dist eval, missing/empty src, invalid manifests, and dependency checks (CODE-012)", async () => {
    const lintModule = await loadLintModule();
    const minimalPackageFiles = {
      "src/index.ts": "export const ready = true;\n",
      "dist/index.js": "export const ready = true;\n"
    };
    const filesystemBranchCases = [
      {
        label: "dist containing only .d.ts files",
        layout: {
          files: {
            "src/index.ts": "export const ready = true;\n",
            "dist/index.d.ts": "export declare const ready: boolean;\n"
          }
        },
        expectOk: false
      },
      {
        label: "forbidden eval inside dist/index.js",
        layout: { files: { "src/index.ts": "export const ready = true;\n", "dist/index.js": "eval(untrustedCode);\n" } },
        expectOk: false
      },
      { label: "missing src directory", layout: { files: { "dist/index.js": "export const ready = true;\n" } }, expectOk: false },
      { label: "empty src directory", layout: { emptyDirectories: ["src"], files: { "dist/index.js": "export const ready = true;\n" } }, expectOk: false },
      {
        label: "missing package.json",
        layout: { files: minimalPackageFiles },
        beforeLint: (packageDirectory) => fs.unlinkSync(path.join(packageDirectory, "package.json")),
        expectOk: false
      },
      { label: "invalid JSON package.json", layout: { manifestText: "{malformed-json", files: minimalPackageFiles }, expectOk: false },
      { label: "non-object manifest root", layout: { manifestText: "[]", files: minimalPackageFiles }, expectOk: false },
      {
        label: "extra and wrong-version dependencies",
        layout: {
          manifestText: JSON.stringify({ dependencies: { "@open-hex/protocol-types": "^1.0.0", lodash: "^4.0.0" } }),
          files: minimalPackageFiles
        },
        expectOk: false
      },
      {
        label: "non-empty optionalDependencies",
        layout: {
          manifestText: JSON.stringify({
            dependencies: { "@open-hex/protocol-types": "workspace:*" },
            optionalDependencies: { fsevents: "^2.0.0" }
          }),
          files: minimalPackageFiles
        },
        expectOk: false
      },
      { label: "clean valid package neighbor", layout: { files: minimalPackageFiles }, expectOk: true }
    ];

    for (const branchCase of filesystemBranchCases) {
      const report = withTemporaryPackage(branchCase.layout, (packageDirectory) => {
        if (branchCase.beforeLint) {
          branchCase.beforeLint(packageDirectory);
        }
        return lintModule.lintPackage(packageDirectory);
      });
      assert.equal(report.ok, branchCase.expectOk, `Unexpected ok status for ${branchCase.label}`);
      assert.equal(report.violations.length === 0, branchCase.expectOk, `Unexpected violations for ${branchCase.label}`);
    }
  });

  /** Verifies lintPackage fails closed with a symbolic-link violation when src/ contains a directory junction or symlink. */
  it("fails closed with a symbolic-link violation on a directory junction inside src/ (CODE-012)", async () => {
    const lintModule = await loadLintModule();
    const externalTargetDirectory = fs.mkdtempSync(
      path.join(os.tmpdir(), "open-hex-lint-junction-target-")
    );
    try {
      const junctionReport = withTemporaryPackage(
        {
          files: {
            "src/index.ts": "export const ready = true;\n",
            "dist/index.js": "export const ready = true;\n"
          }
        },
        (packageDirectory) => {
          const linkedPath = path.join(packageDirectory, "src/linked_external");
          let restoreLstatSync = null;
          try {
            fs.symlinkSync(
              externalTargetDirectory,
              linkedPath,
              process.platform === "win32" ? "junction" : "dir"
            );
          } catch (symlinkError) {
            if (symlinkError && symlinkError.code === "EPERM") {
              // Restricted Windows sandboxes block reparse points; fall back to stubbing lstatSync for linkedPath.
              fs.mkdirSync(linkedPath);
              const originalLstatSync = fs.lstatSync;
              const resolvedLinkedPath = path.resolve(linkedPath);
              fs.lstatSync = (targetPath, options) => {
                if (path.resolve(String(targetPath)) === resolvedLinkedPath) {
                  return { isSymbolicLink: () => true, isDirectory: () => false, isFile: () => false };
                }
                return originalLstatSync.call(fs, targetPath, options);
              };
              restoreLstatSync = () => {
                fs.lstatSync = originalLstatSync;
              };
            } else {
              throw symlinkError;
            }
          }
          try {
            return lintModule.lintPackage(packageDirectory);
          } finally {
            if (restoreLstatSync !== null) {
              restoreLstatSync();
            }
          }
        }
      );
      assert.equal(junctionReport.ok, false);
      assert.equal(
        junctionReport.violations.some((violation) => violation.includes("symbolic links")),
        true
      );
    } finally {
      fs.rmSync(externalTargetDirectory, { recursive: true, force: true });
    }
  });
});

/** Tests Step 5.3 Iteration 3 regressions for AST destructuring/string-folding/reference evasions and URL-smuggled specifiers (INV-7; CODE-001, CODE-002). */
describe("Step 5.3 Iteration 3 regressions: AST evasion patterns and URL-smuggled module specifiers (CODE-001–CODE-002)", () => {
  /** Verifies assignment/loop constructor and getBuiltinModule destructuring, folded bracket keys, and triple-slash path references fail while clean neighbors pass. */
  it("rejects assignment or loop constructor and getBuiltinModule destructuring, folded string keys, and outside triple-slash references while allowing clean neighbors (CODE-001)", async () => {
    const lintModule = await loadLintModule();
    const evasionCases = [
      {
        label: "assignment destructuring of constructor",
        sourceCode: "let fn; ({ constructor: fn } = () => {});",
        expectViolation: true
      },
      {
        label: "computed assignment destructuring of constructor",
        sourceCode: 'let fn; ({ ["constructor"]: fn } = () => {});',
        expectViolation: true
      },
      {
        label: "shorthand assignment destructuring of constructor",
        sourceCode: "let constructor; ({ constructor } = () => {});",
        expectViolation: true
      },
      {
        label: "array-nested assignment destructuring of constructor",
        sourceCode: "let fn; ([{ constructor: fn }] = [() => {}]);",
        expectViolation: true
      },
      {
        label: "for-of loop destructuring of constructor",
        sourceCode: "let fn; for ({ constructor: fn } of [() => {}]) {}",
        expectViolation: true
      },
      {
        label: "assignment destructuring of getBuiltinModule",
        sourceCode: "let fn; ({ getBuiltinModule: fn } = sourceValue);",
        expectViolation: true
      },
      {
        label: "variable binding destructuring of getBuiltinModule",
        sourceCode: "const { getBuiltinModule: loader } = sourceValue;",
        expectViolation: true
      },
      {
        label: "concatenated string bracket access to constructor",
        sourceCode: 'const ctor = (() => {})["con" + "structor"];',
        expectViolation: true
      },
      {
        label: "template-folded bracket access to constructor",
        sourceCode: 'const ctor = (() => {})[`con${"structor"}`];',
        expectViolation: true
      },
      {
        label: "variable binding destructuring of constructor",
        sourceCode: "const { constructor: FunctionCtor } = () => {};",
        expectViolation: true
      },
      {
        label: "triple-slash path reference escaping src directory",
        sourceCode: '/// <reference path="../outside.ts" />\nexport const value = 1;',
        expectViolation: true
      },
      {
        label: "clean assignment destructuring and string concatenation neighbor",
        sourceCode:
          'let label; ({ title: label } = { title: "ok" }); const combined = "con" + "cat"; export const summary = `${label}-${combined}`;',
        expectViolation: false
      }
    ];

    for (const evasionCase of evasionCases) {
      const violations = lintModule.scanSourceForForbiddenUsage(
        evasionCase.sourceCode,
        "src/evasion.ts"
      );
      assert.ok(Array.isArray(violations), `Expected array of violations for ${evasionCase.label}`);
      assert.equal(
        violations.length > 0,
        evasionCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${evasionCase.label}`
      );
    }
  });

  /** Verifies percent-encoded traversal, query strings, and fragments in module specifiers fail while clean imports pass. */
  it("rejects percent-encoded traversal, query parameters, and fragments in import specifiers while allowing clean imports (CODE-002)", async () => {
    const lintModule = await loadLintModule();
    const specifierCases = [
      {
        label: "lowercase percent-encoded parent escape",
        sourceCode: 'import "./%2e%2e/scripts/lint.mjs";',
        expectViolation: true
      },
      {
        label: "uppercase percent-encoded parent escape",
        sourceCode: 'import "./%2E%2E/package.json";',
        expectViolation: true
      },
      {
        label: "nested percent-encoded double parent escape",
        sourceCode: 'import "./sub/%2e%2e/%2e%2e/scripts/lint.mjs";',
        expectViolation: true
      },
      {
        label: "percent-encoded protocol-types parent escape",
        sourceCode: 'import "@open-hex/protocol-types/%2e%2e/other";',
        expectViolation: true
      },
      {
        label: "relative import with query string",
        sourceCode: 'import "./results.js?query=1";',
        expectViolation: true
      },
      {
        label: "relative import with fragment identifier",
        sourceCode: 'import "./results.js#fragment";',
        expectViolation: true
      },
      {
        label: "clean relative and protocol-types imports neighbor",
        sourceCode: 'import "./results.js"; import "@open-hex/protocol-types";',
        expectViolation: false
      }
    ];

    for (const specifierCase of specifierCases) {
      const violations = lintModule.scanSourceForForbiddenUsage(
        specifierCase.sourceCode,
        "src/specifier.ts"
      );
      assert.ok(
        Array.isArray(violations),
        `Expected array of violations for ${specifierCase.label}`
      );
      assert.equal(
        violations.length > 0,
        specifierCase.expectViolation,
        `Unexpected violation count (${violations.length}) for ${specifierCase.label}`
      );
    }
  });
});
