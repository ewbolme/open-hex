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
