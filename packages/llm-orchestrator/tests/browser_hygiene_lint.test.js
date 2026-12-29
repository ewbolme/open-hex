/**
 * Offline unit tests for the TypeScript AST browser-hygiene and package-boundary
 * linter in `scripts/lint.mjs` (`design.md` §2.2.1, §4.3.1; covers `G-1`, `INV-5`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { lintPackage, scanSourceForForbiddenUsage } from "../scripts/lint.mjs";
import { createTemporaryDirectory } from "./test_env_helpers.js";

/** Creates a synthetic split-build package with compliant manifest and tsconfig files for `lintPackage`. */
function createSyntheticLintPackage(rootDirectory, overrides = {}) {
  const manifest = {
    name: "@open-hex/llm-orchestrator",
    version: "0.1.0",
    private: true,
    type: "module",
    exports: {
      ".": { types: "./dist/browser/index.d.ts", import: "./dist/browser/index.js" },
      "./node": { types: "./dist/node/index.d.ts", import: "./dist/node/index.js" }
    },
    bin: { "open-hex-cli": "./dist/node/cli.js" },
    dependencies: {
      "@open-hex/protocol-types": "workspace:*",
      "@open-hex/agent-prompts-and-memory": "workspace:*"
    },
    peerDependencies: { "@open-hex/wasm-bridge": ">=0.1.0" },
    peerDependenciesMeta: { "@open-hex/wasm-bridge": { optional: true } },
    devDependencies: { "@types/node": "^22.0.0" },
    ...(overrides.manifest ?? {})
  };
  const browserTsconfig = {
    compilerOptions: {
      target: "ES2024",
      lib: ["ES2024", "DOM"],
      types: [],
      module: "NodeNext",
      moduleResolution: "NodeNext",
      strict: true,
      declaration: true,
      rootDir: "./src/browser",
      outDir: "./dist/browser"
    },
    include: ["src/browser/**/*.ts"]
  };
  const nodeTsconfig = {
    compilerOptions: {
      target: "ES2024",
      lib: ["ES2024"],
      types: ["node"],
      module: "NodeNext",
      moduleResolution: "NodeNext",
      strict: true,
      declaration: true,
      rootDir: "./src/node",
      outDir: "./dist/node"
    },
    include: ["src/node/**/*.ts"]
  };
  const defaultCode =
    "export async function check(url: string): Promise<number> { const response = await fetch(url); return response.status; }\n";
  const defaultCompiled =
    "export async function check(url) { const response = await fetch(url); return response.status; }\n";

  fs.mkdirSync(path.join(rootDirectory, "src", "browser"), { recursive: true });
  fs.mkdirSync(path.join(rootDirectory, "dist", "browser"), { recursive: true });
  fs.writeFileSync(path.join(rootDirectory, "package.json"), JSON.stringify(manifest, null, 2));
  fs.writeFileSync(path.join(rootDirectory, "tsconfig.browser.json"), JSON.stringify(browserTsconfig, null, 2));
  fs.writeFileSync(path.join(rootDirectory, "tsconfig.node.json"), JSON.stringify(nodeTsconfig, null, 2));
  fs.writeFileSync(
    path.join(rootDirectory, "src", "browser", "index.ts"),
    overrides.srcBrowserSource ?? defaultCode
  );
  fs.writeFileSync(
    path.join(rootDirectory, "dist", "browser", "index.js"),
    overrides.distBrowserSource ?? defaultCompiled
  );
}

/** G-1 & INV-5: AST scanning of browser source modules in scanSourceForForbiddenUsage. */
describe("scanSourceForForbiddenUsage AST browser hygiene (G-1, INV-5)", () => {
  /** Verifies Web APIs, TypeScript type syntax, approved workspace imports, and benign strings/comments/properties pass cleanly. */
  test("allows Web APIs, TypeScript syntax, approved workspace imports, and benign strings or property keys", () => {
    const cleanBrowserModule = [
      'import type { FowView } from "@open-hex/protocol-types";',
      'import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";',
      'import { buildReportPrompt } from "@open-hex/agent-prompts-and-memory";',
      "// Benign comment mentioning node:fs, process, Buffer, and eval.",
      "export interface BrowserCheckResult { readonly status: number; readonly process: number; readonly label: string; }",
      "export async function runBrowserCheck(endpointUrl: string, view?: FowView): Promise<BrowserCheckResult> {",
      "  const controller = new AbortController();",
      "  const parsedUrl = new URL(endpointUrl);",
      '  const headers = new Headers({ "content-type": "application/json" });',
      "  const encoded = new TextEncoder().encode(PROTOCOL_ABI_VERSION);",
      "  const timerId = setTimeout(() => controller.abort(), 50);",
      "  clearTimeout(timerId);",
      '  const bridge = await import("@open-hex/wasm-bridge");',
      "  const response = await fetch(parsedUrl, { headers, signal: controller.signal });",
      '  const benignObject = { process: 1, label: "node:fs eval Buffer" };',
      "  return { status: response.status + encoded.length + Number(Boolean(bridge && buildReportPrompt && WebAssembly && view)), ...benignObject };",
      "}"
    ].join("\n");

    const violations = scanSourceForForbiddenUsage(cleanBrowserModule, "src/browser/clean.ts");
    assert.deepEqual(violations, []);
  });

  /** Verifies node:* imports, third-party imports, Node globals, direct/indirect eval, Function, and getBuiltinModule are rejected. */
  test("rejects node:* imports, third-party imports, Node globals, direct/indirect eval, Function, and getBuiltinModule", () => {
    const forbiddenCases = [
      { label: "static node:fs import", code: 'import fs from "node:fs"; export const read = fs.readFileSync;' },
      { label: "dynamic node:http import", code: 'export async function load() { return import("node:http"); }' },
      { label: "third-party bare import", code: 'import axios from "axios"; export const client = axios;' },
      { label: "process global access", code: "export const token = process.env.API_KEY;" },
      { label: "Buffer global access", code: 'export const bytes = Buffer.from("abc");' },
      { label: "require call", code: 'export const moduleRef = require("fs");' },
      { label: "direct eval call", code: 'export const evaluated = eval("1 + 1");' },
      { label: "indirect eval call", code: 'export const evaluated = (0, eval)("1 + 1");' },
      { label: "new Function call", code: 'export const constructed = new Function("return 1");' },
      { label: "globalThis.Function access", code: 'export const constructed = globalThis.Function("return 1");' },
      { label: "globalThis.Buffer access", code: 'export const bytes = globalThis.Buffer.from("a");' },
      { label: "globalThis.process access", code: "export const nodeProcess = globalThis.process;" },
      { label: "unmasked getBuiltinModule destructuring", code: "export function inspect(host) { const { getBuiltinModule } = host; return getBuiltinModule; }" },
      { label: "__dirname Node global", code: "export const currentDirectory = __dirname;" },
      { label: "__filename Node global", code: "export const currentFile = __filename;" }
    ];
    for (const forbiddenCase of forbiddenCases) {
      const violations = scanSourceForForbiddenUsage(forbiddenCase.code, "src/browser/bad.ts");
      assert.ok(violations.length > 0, `Expected violation for ${forbiddenCase.label}`);
    }
  });
});

/** G-1 & INV-5: split package manifest, tsconfig, src/browser, and dist/browser validation in lintPackage. */
describe("lintPackage manifest and dual-directory validation (G-1, INV-5)", () => {
  /** Verifies lintPackage passes on a valid synthetic package containing compliant manifest, tsconfigs, src/browser, and dist/browser. */
  test("passes on a compliant synthetic split-build package layout", () => {
    const temporary = createTemporaryDirectory("lint-valid");
    try {
      const validPackageDirectory = path.join(temporary.directoryPath, "valid_package");
      createSyntheticLintPackage(validPackageDirectory);
      const report = lintPackage(validPackageDirectory);
      assert.equal(report.ok, true);
      assert.deepEqual(report.violations, []);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies lintPackage fails independently on manifest defects, src/browser-only violations, and dist/browser-only violations. */
  test("rejects manifest export/bin/dependency defects and independent src/browser or dist/browser violations", () => {
    const temporary = createTemporaryDirectory("lint-invalid");
    try {
      const invalidPackageCases = [
        {
          label: "third-party runtime dependency",
          overrides: {
            manifest: {
              dependencies: {
                "@open-hex/protocol-types": "workspace:*",
                "@open-hex/agent-prompts-and-memory": "workspace:*",
                lodash: "^4.17.21"
              }
            }
          }
        },
        {
          label: "missing browser root export",
          overrides: {
            manifest: {
              exports: { "./node": { types: "./dist/node/index.d.ts", import: "./dist/node/index.js" } }
            }
          }
        },
        {
          label: "missing ./node export",
          overrides: {
            manifest: {
              exports: { ".": { types: "./dist/browser/index.d.ts", import: "./dist/browser/index.js" } }
            }
          }
        },
        {
          label: "missing open-hex-cli bin entry",
          overrides: { manifest: { bin: {} } }
        },
        {
          label: "non-optional wasm-bridge peerDependency",
          overrides: { manifest: { peerDependenciesMeta: {} } }
        },
        {
          label: "violation strictly in src/browser while dist/browser is clean",
          overrides: {
            srcBrowserSource: 'import fs from "node:fs"; export const ok = Boolean(fs);\n'
          }
        },
        {
          label: "violation strictly in dist/browser while src/browser is clean",
          overrides: {
            distBrowserSource: 'import fs from "node:fs"; export const ok = Boolean(fs);\n'
          }
        }
      ];

      for (let i = 0; i < invalidPackageCases.length; i += 1) {
        const invalidCase = invalidPackageCases[i];
        const caseDirectory = path.join(temporary.directoryPath, `invalid_package_${i}`);
        createSyntheticLintPackage(caseDirectory, invalidCase.overrides);
        const report = lintPackage(caseDirectory);
        assert.equal(report.ok, false, invalidCase.label);
        assert.ok(report.violations.length > 0, invalidCase.label);
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** Code Critic regression: global-root aliasing, spread, comma, and Reflect.get bypass guards. */
describe("Browser hygiene linter Code Critic regressions (CODE-026)", () => {
  /** CODE-026: Verifies globalThis aliasing, comma, spread, and Reflect.get bypasses fail while direct globalThis.fetch passes. */
  test("rejects globalThis aliasing, comma-expression, object-spread, and Reflect.get bypasses while permitting direct globalThis.fetch", () => {
    const bypassCases = [
      { label: "globalThis alias", code: "const host = globalThis; export const p = host.process;" },
      { label: "comma-wrapped computed Function", code: 'export const f = (0, globalThis)["Function"];' },
      { label: "object-spread globalThis", code: "export const c = ({ ...globalThis }).process;" },
      { label: "Reflect.get globalThis process", code: 'export const r = Reflect.get(globalThis, "process");' }
    ];
    for (const bypassCase of bypassCases) {
      const violations = scanSourceForForbiddenUsage(bypassCase.code, "src/browser/bypass.ts");
      assert.ok(violations.length > 0, `Expected violation for ${bypassCase.label}`);
    }

    const directFetchViolations = scanSourceForForbiddenUsage(
      "export const fetchReference = globalThis.fetch;\n",
      "src/browser/valid_global_fetch.ts"
    );
    assert.deepEqual(directFetchViolations, []);
  });
});
