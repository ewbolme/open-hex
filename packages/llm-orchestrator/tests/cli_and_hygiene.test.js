/**
 * Offline integration tests for `open-hex-cli` (`run`, `inspect`, `step`, `replay`,
 * `serve`) over real `open-hex-stdio-host` plus AST browser-hygiene lint tests for
 * `scripts/lint.mjs` (`design.md` §2.2.1, §2.3.5, §4.3.1; covers `G-1`, `G-6`,
 * `INV-1`, `INV-2`, `INV-5`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { describe, test } from "node:test";
import { runCli } from "../dist/node/index.js";
import { lintPackage, scanSourceForForbiddenUsage } from "../scripts/lint.mjs";
import {
  ILLEGAL_UK_GROUND_MOVE_ACTION,
  LEGAL_UK_GROUND_MOVE_ACTION,
  allocateLoopbackPort,
  assertNoSecretLeaked,
  createLocalLauncherConfig,
  createTemporaryDirectory,
  resolveBuiltStdioHostBinary,
  writeMinimalLandScenarioDirectory
} from "./fixtures.js";

/** Runs `runCli` capturing stdout/stderr lines cleanly without touching real stdio streams. */
async function invokeCapturedCli(argumentsList, options = {}) {
  const stdoutLines = [];
  const stderrLines = [];
  const exitCode = await runCli(argumentsList, {
    stdout(line) {
      stdoutLines.push(line);
    },
    stderr(line) {
      stderrLines.push(line);
    },
    env: options.env ?? {},
    cwd: options.cwd,
    signal: options.signal
  });
  return {
    exitCode,
    stdoutText: stdoutLines.join("\n"),
    stderrText: stderrLines.join("\n"),
    stdoutLines,
    stderrLines
  };
}

/** Creates a minimal compliant synthetic package directory for `lintPackage` unit testing. */
function createSyntheticLintPackage(rootDirectory, manifestOverrides = {}, browserSource = null) {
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
    ...manifestOverrides
  };
  const cleanBrowserCode =
    browserSource ??
    'export async function check(url) { const response = await fetch(url); return response.status; }\n';

  fs.mkdirSync(path.join(rootDirectory, "src", "browser"), { recursive: true });
  fs.mkdirSync(path.join(rootDirectory, "dist", "browser"), { recursive: true });
  fs.writeFileSync(path.join(rootDirectory, "package.json"), JSON.stringify(manifest, null, 2));
  fs.writeFileSync(path.join(rootDirectory, "src", "browser", "index.ts"), cleanBrowserCode);
  fs.writeFileSync(path.join(rootDirectory, "dist", "browser", "index.js"), cleanBrowserCode);
}

/** G-6 & INV-1: CLI inspect and step over real open-hex-stdio-host. */
describe("open-hex-cli inspect and step over real open-hex-stdio-host (G-6, INV-1)", () => {
  test("inspect outputs player-visible FowView in plain and --json modes with zero hidden enemy leakage", async () => {
    const temporary = createTemporaryDirectory("cli-inspect");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const engineBin = resolveBuiltStdioHostBinary();

      const plainRun = await invokeCapturedCli([
        "inspect",
        "--scenario",
        scenarioDirectory,
        "--side",
        "allies",
        "--engine-bin",
        engineBin
      ]);
      assert.equal(plainRun.exitCode, 0);
      assert.ok(plainRun.stdoutText.length > 0);
      assert.equal(plainRun.stdoutText.includes("state_hash"), true);
      assertNoSecretLeaked("inspect plain output", plainRun.stdoutText, ["ger_arm_1"]);

      const jsonRun = await invokeCapturedCli([
        "inspect",
        "--scenario",
        scenarioDirectory,
        "--side",
        "allies",
        "--engine-bin",
        engineBin,
        "--json"
      ]);
      assert.equal(jsonRun.exitCode, 0);
      assertNoSecretLeaked("inspect JSON output", jsonRun.stdoutText, ["ger_arm_1"]);
      const parsedInspect = JSON.parse(jsonRun.stdoutText);
      assert.ok(parsedInspect);
    } finally {
      temporary.cleanup();
    }
  });

  test("step applies legal moves, preserves disk untouched on illegal move Exit 2, blocks mid-turn LLM, ends turn, and runs --run-llm-turn", async () => {
    const temporary = createTemporaryDirectory("cli-step");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const sessionPath = path.join(temporary.directoryPath, "match.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      const legalMoveRun = await invokeCapturedCli([
        "step",
        "--scenario",
        scenarioDirectory,
        "--session",
        sessionPath,
        "--action-json",
        JSON.stringify(LEGAL_UK_GROUND_MOVE_ACTION),
        "--engine-bin",
        engineBin
      ]);
      assert.equal(legalMoveRun.exitCode, 0);
      assert.equal(fs.existsSync(sessionPath), true);

      const savedBeforeIllegal = fs.readFileSync(sessionPath, "utf8");
      const parsedSessionAfterMove = JSON.parse(savedBeforeIllegal);
      assert.equal(parsedSessionAfterMove.hasUncommittedHumanActions, true);

      const illegalMoveRun = await invokeCapturedCli([
        "step",
        "--session",
        sessionPath,
        "--action-json",
        JSON.stringify(ILLEGAL_UK_GROUND_MOVE_ACTION),
        "--engine-bin",
        engineBin
      ]);
      assert.equal(illegalMoveRun.exitCode, 2);
      assert.equal(fs.readFileSync(sessionPath, "utf8"), savedBeforeIllegal);

      const midTurnLlmRun = await invokeCapturedCli([
        "step",
        "--session",
        sessionPath,
        "--run-llm-turn",
        "--mode",
        "mock",
        "--engine-bin",
        engineBin
      ]);
      assert.equal(midTurnLlmRun.exitCode, 2);
      assert.equal(fs.readFileSync(sessionPath, "utf8"), savedBeforeIllegal);

      const endTurnRun = await invokeCapturedCli([
        "step",
        "--session",
        sessionPath,
        "--end-turn",
        "--engine-bin",
        engineBin
      ]);
      assert.equal(endTurnRun.exitCode, 0);
      assert.equal(JSON.parse(fs.readFileSync(sessionPath, "utf8")).hasUncommittedHumanActions, false);

      const llmTurnRun = await invokeCapturedCli([
        "step",
        "--session",
        sessionPath,
        "--run-llm-turn",
        "--mode",
        "mock",
        "--engine-bin",
        engineBin
      ]);
      assert.equal(llmTurnRun.exitCode, 0);

      const replayRun = await invokeCapturedCli([
        "replay",
        "--session",
        sessionPath,
        "--engine-bin",
        engineBin
      ]);
      assert.equal(replayRun.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });
});

/** G-6 & INV-2: CLI run, replay parity, benchmark threshold Exit 3, and CINV-3 canary scrubbing. */
describe("open-hex-cli run, replay, benchmark exit 3, and CINV-3 scrubbing (G-6, INV-2)", () => {
  test("run supports --mode fallback exemption, --mode mock with .jsonl telemetry, and Turn-0 replay verification", async () => {
    const temporary = createTemporaryDirectory("cli-run");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const fallbackSessionPath = path.join(temporary.directoryPath, "fallback.session.json");
      const mockSessionPath = path.join(temporary.directoryPath, "mock.session.json");
      const logJsonlPath = path.join(temporary.directoryPath, "run.jsonl");
      const engineBin = resolveBuiltStdioHostBinary();

      // --mode fallback is exempt from benchmark fallback threshold even with --max-fallback-rate 0.
      const fallbackRun = await invokeCapturedCli([
        "run",
        "--scenario",
        scenarioDirectory,
        "--mode",
        "fallback",
        "--turns",
        "2",
        "--max-fallback-rate",
        "0",
        "--session",
        fallbackSessionPath,
        "--replay-verify",
        "--engine-bin",
        engineBin
      ]);
      assert.equal(fallbackRun.exitCode, 0);

      const mockRun = await invokeCapturedCli([
        "run",
        "--scenario",
        scenarioDirectory,
        "--mode",
        "mock",
        "--turns",
        "2",
        "--session",
        mockSessionPath,
        "--log-jsonl",
        logJsonlPath,
        "--replay-verify",
        "--engine-bin",
        engineBin,
        "--json"
      ]);
      assert.equal(mockRun.exitCode, 0);
      assert.doesNotThrow(() => JSON.parse(mockRun.stdoutText));

      const sessionObject = JSON.parse(fs.readFileSync(mockSessionPath, "utf8"));
      assert.equal(sessionObject.session_version, "1.0");
      assert.ok(sessionObject.checkpoints.length >= 2);
      assert.equal(sessionObject.apiKey, undefined);

      const jsonlLines = fs
        .readFileSync(logJsonlPath, "utf8")
        .trim()
        .split(/\r?\n/)
        .filter((line) => line.length > 0);
      assert.ok(jsonlLines.length >= 1);
      const firstRecord = JSON.parse(jsonlLines[0]);
      assert.ok(firstRecord.correlation);

      // Tampering checkpoint hash fails replay with Exit 1; adding credential key fails with Exit 2.
      const tamperedHashPath = path.join(temporary.directoryPath, "tampered_hash.session.json");
      const tamperedHashSession = structuredClone(sessionObject);
      tamperedHashSession.checkpoints[0].stateHash = "0".repeat(64);
      fs.writeFileSync(tamperedHashPath, JSON.stringify(tamperedHashSession));
      const tamperedHashReplay = await invokeCapturedCli([
        "replay",
        "--session",
        tamperedHashPath,
        "--engine-bin",
        engineBin
      ]);
      assert.equal(tamperedHashReplay.exitCode, 1);

      const credentialLeakPath = path.join(temporary.directoryPath, "credential.session.json");
      fs.writeFileSync(
        credentialLeakPath,
        JSON.stringify({ ...sessionObject, apiKey: "forbidden-secret" })
      );
      const credentialReplay = await invokeCapturedCli([
        "replay",
        "--session",
        credentialLeakPath,
        "--engine-bin",
        engineBin
      ]);
      assert.equal(credentialReplay.exitCode, 2);
    } finally {
      temporary.cleanup();
    }
  });

  test("returns Exit 3 on benchmark fallback threshold breach while scrubbing apiKeyEnv secret and baseUrl across all outputs", async () => {
    const temporary = createTemporaryDirectory("cli-benchmark-scrub");
    const canarySecret = "sk-cli-canary-secret-445566";
    const mockPort = await allocateLoopbackPort();
    const failingUpstreamServer = http.createServer((_request, response) => {
      response.writeHead(401, { "content-type": "application/json" });
      response.end(
        JSON.stringify({
          error: `Unauthorized ${canarySecret} at http://127.0.0.1:${mockPort}/secret-gateway/v1`
        })
      );
    });
    await new Promise((resolve) => failingUpstreamServer.listen(mockPort, "127.0.0.1", resolve));

    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const providerBaseUrl = `http://127.0.0.1:${mockPort}/secret-gateway/v1`;
      const configPath = path.join(temporary.directoryPath, "runtime.config.json");
      const sessionPath = path.join(temporary.directoryPath, "llm.session.json");
      const logJsonlPath = path.join(temporary.directoryPath, "llm.jsonl");
      fs.writeFileSync(
        configPath,
        JSON.stringify({
          config_version: "1.0",
          providers: {
            local_failing: {
              providerId: "local_failing",
              kind: "openai_compatible",
              baseUrl: providerBaseUrl,
              defaultModel: "gpt-4o",
              apiKeyEnv: "OPENHEX_TEST_CANARY_KEY"
            }
          },
          powerProviderMap: { uk: "local_failing", germany: "local_failing" },
          limits: { maxTransportRetries: 0, maxSemanticRetries: 0 }
        })
      );

      const cliRun = await invokeCapturedCli(
        [
          "run",
          "--scenario",
          scenarioDirectory,
          "--mode",
          "llm",
          "--config",
          configPath,
          "--turns",
          "1",
          "--max-fallback-rate",
          "0.1",
          "--session",
          sessionPath,
          "--log-jsonl",
          logJsonlPath,
          "--engine-bin",
          resolveBuiltStdioHostBinary()
        ],
        { env: { OPENHEX_TEST_CANARY_KEY: canarySecret } }
      );

      assert.equal(cliRun.exitCode, 3);
      const combinedArtifacts = [
        cliRun.stdoutText,
        cliRun.stderrText,
        fs.existsSync(logJsonlPath) ? fs.readFileSync(logJsonlPath, "utf8") : "",
        fs.existsSync(sessionPath) ? fs.readFileSync(sessionPath, "utf8") : ""
      ].join("\n");
      assertNoSecretLeaked("CLI Exit 3 outputs and logs", combinedArtifacts, [
        canarySecret,
        providerBaseUrl,
        `127.0.0.1:${mockPort}`
      ]);
    } finally {
      await new Promise((resolve) => failingUpstreamServer.close(resolve));
      temporary.cleanup();
    }
  });
});

/** G-6 & INV-2: CLI serve lifecycle, Exit 4 bind conflict, and flag/config Exit 2 validation matrix. */
describe("open-hex-cli serve lifecycle and flag validation matrix (G-6, INV-2)", () => {
  test("serve binds, shuts down cleanly with Exit 0 on signal abort, exits 4 on EADDRINUSE, and rejects credential launcher configs with Exit 2", async () => {
    const temporary = createTemporaryDirectory("cli-serve");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const port = await allocateLoopbackPort();
      const abortController = new AbortController();

      const abortTimer = setTimeout(() => abortController.abort(), 150);
      let serveOutcome;
      try {
        serveOutcome = await invokeCapturedCli(
          ["serve", "--port", String(port), "--scenario-dir", scenarioDirectory],
          { signal: abortController.signal }
        );
      } finally {
        clearTimeout(abortTimer);
      }
      assert.equal(serveOutcome.exitCode, 0);
      assert.equal(serveOutcome.stdoutText.includes(`http://127.0.0.1:${port}`), true);

      const occupiedPort = await allocateLoopbackPort();
      const blocker = http.createServer((_request, response) => response.end("busy"));
      await new Promise((resolve) => blocker.listen(occupiedPort, "127.0.0.1", resolve));
      try {
        const conflictRun = await invokeCapturedCli(["serve", "--port", String(occupiedPort)]);
        assert.equal(conflictRun.exitCode, 4);
      } finally {
        await new Promise((resolve) => blocker.close(resolve));
      }

      const credentialLauncherConfigPath = path.join(temporary.directoryPath, "bad_serve.json");
      fs.writeFileSync(
        credentialLauncherConfigPath,
        JSON.stringify({ ...createLocalLauncherConfig(), apiKey: "forbidden-in-launcher" })
      );
      const badConfigRun = await invokeCapturedCli([
        "serve",
        "--config",
        credentialLauncherConfigPath
      ]);
      assert.equal(badConfigRun.exitCode, 2);
    } finally {
      temporary.cleanup();
    }
  });

  test("exits 2 on flag conflicts, unset apiKeyEnv, Node-mode proxyUrl, invalid config_version, and missing explicit paths", async () => {
    const temporary = createTemporaryDirectory("cli-conflicts");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const existingSessionPath = path.join(temporary.directoryPath, "existing.session.json");
      fs.writeFileSync(existingSessionPath, "{}");

      const unsetEnvConfigPath = path.join(temporary.directoryPath, "unset_env.json");
      fs.writeFileSync(
        unsetEnvConfigPath,
        JSON.stringify({
          config_version: "1.0",
          providers: {
            cloud: {
              providerId: "cloud",
              kind: "openai_compatible",
              baseUrl: "https://api.openai.com/v1",
              defaultModel: "gpt-4o",
              apiKeyEnv: "UNSET_OPENHEX_KEY"
            }
          },
          powerProviderMap: { uk: "cloud" }
        })
      );

      const proxyUrlNodeConfigPath = path.join(temporary.directoryPath, "proxy_node.json");
      fs.writeFileSync(
        proxyUrlNodeConfigPath,
        JSON.stringify({
          config_version: "1.0",
          proxyUrl: "/api/llm/proxy",
          providers: {
            mock_primary: {
              providerId: "mock_primary",
              kind: "mock",
              baseUrl: "http://127.0.0.1:11434/v1",
              defaultModel: "mock"
            }
          },
          powerProviderMap: { uk: "mock_primary" }
        })
      );

      const badVersionConfigPath = path.join(temporary.directoryPath, "bad_version.json");
      fs.writeFileSync(badVersionConfigPath, JSON.stringify({ config_version: "0.9" }));

      const archiveStubPath = path.join(temporary.directoryPath, "stub.openhex");
      fs.writeFileSync(archiveStubPath, "PK\x03\x04");

      const exitTwoCases = [
        { label: "run --turns 0", argumentsList: ["run", "--scenario", scenarioDirectory, "--turns", "0"] },
        {
          label: "inspect --scenario and --session conflict",
          argumentsList: ["inspect", "--scenario", scenarioDirectory, "--session", existingSessionPath]
        },
        {
          label: "step --scenario with existing --session",
          argumentsList: ["step", "--scenario", scenarioDirectory, "--session", existingSessionPath, "--end-turn"]
        },
        {
          label: "step --seed with existing --session",
          argumentsList: ["step", "--session", existingSessionPath, "--seed", "0000000000000001", "--end-turn"]
        },
        {
          label: "step --action-json and --run-llm-turn conflict",
          argumentsList: [
            "step",
            "--session",
            existingSessionPath,
            "--action-json",
            "{}",
            "--run-llm-turn"
          ]
        },
        {
          label: "step --run-llm-turn and --end-turn conflict",
          argumentsList: ["step", "--session", existingSessionPath, "--run-llm-turn", "--end-turn"]
        },
        {
          label: "serve --scenario-dir and --scenario-archive conflict",
          argumentsList: ["serve", "--scenario-dir", scenarioDirectory, "--scenario-archive", archiveStubPath]
        },
        {
          label: "serve missing explicit --web-dist",
          argumentsList: ["serve", "--web-dist", path.join(temporary.directoryPath, "missing_web")]
        },
        {
          label: "run --mode llm with unset apiKeyEnv",
          argumentsList: ["run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", unsetEnvConfigPath]
        },
        {
          label: "run --mode llm with browser proxyUrl in Node CLI",
          argumentsList: ["run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", proxyUrlNodeConfigPath]
        },
        {
          label: "incompatible config_version",
          argumentsList: ["run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", badVersionConfigPath]
        },
        {
          label: "unknown CLI flag",
          argumentsList: ["inspect", "--scenario", scenarioDirectory, "--nonexistent-flag"]
        }
      ];

      for (const exitCase of exitTwoCases) {
        const cliRun = await invokeCapturedCli(exitCase.argumentsList, { env: {} });
        assert.equal(cliRun.exitCode, 2, `${exitCase.label}: got exit ${cliRun.exitCode}`);
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** G-1 & INV-5: AST browser-hygiene and package-boundary verification in scripts/lint.mjs. */
describe("scripts/lint.mjs AST browser hygiene and manifest validation (G-1, INV-5)", () => {
  test("allows standard Web APIs and approved workspace/optional-wasm imports in browser source", () => {
    const cleanBrowserModule = [
      'import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";',
      'import { buildReportPrompt } from "@open-hex/agent-prompts-and-memory";',
      "export async function runBrowserCheck(endpointUrl) {",
      "  const controller = new AbortController();",
      "  const parsedUrl = new URL(endpointUrl);",
      "  const headers = new Headers({ 'content-type': 'application/json' });",
      "  const encoded = new TextEncoder().encode(PROTOCOL_ABI_VERSION);",
      "  const timerId = setTimeout(() => controller.abort(), 50);",
      "  clearTimeout(timerId);",
      '  const bridge = await import("@open-hex/wasm-bridge");',
      "  const response = await fetch(parsedUrl, { headers, signal: controller.signal });",
      "  return { status: response.status, bytes: encoded.length, bridge, buildReportPrompt, wasm: WebAssembly };",
      "}"
    ].join("\n");

    const violations = scanSourceForForbiddenUsage(cleanBrowserModule, "src/browser/clean.ts");
    assert.deepEqual(violations, []);
  });

  test("rejects node:* imports, third-party imports, Node globals, dynamic eval, and getBuiltinModule", () => {
    const forbiddenCases = [
      { label: "static node:fs import", code: 'import fs from "node:fs"; export const read = fs.readFileSync;' },
      { label: "dynamic node:http import", code: 'export async function load() { return import("node:http"); }' },
      { label: "third-party bare import", code: 'import axios from "axios"; export const client = axios;' },
      { label: "process global access", code: "export const token = process.env.API_KEY;" },
      { label: "Buffer global access", code: 'export const bytes = Buffer.from("abc");' },
      { label: "require call", code: 'export const fsModule = require("fs");' },
      { label: "direct eval call", code: 'export const result = eval("1 + 1");' },
      { label: "new Function call", code: 'export const dynamicFn = new Function("return 1");' },
      { label: "globalThis.process access", code: "export const nodeProcess = globalThis.process;" },
      { label: "getBuiltinModule bypass", code: 'export const mod = process.getBuiltinModule("node:fs");' }
    ];

    for (const forbiddenCase of forbiddenCases) {
      const violations = scanSourceForForbiddenUsage(forbiddenCase.code, "src/browser/bad.ts");
      assert.ok(violations.length > 0, `Expected violation for ${forbiddenCase.label}`);
    }
  });

  test("lintPackage accepts valid split manifest and rejects missing exports, third-party deps, non-optional wasm peer, and browser violations", () => {
    const temporary = createTemporaryDirectory("lint-pkg");
    try {
      const validPackageDirectory = path.join(temporary.directoryPath, "valid_package");
      createSyntheticLintPackage(validPackageDirectory);
      const validReport = lintPackage(validPackageDirectory);
      assert.equal(validReport.ok, true);
      assert.deepEqual(validReport.violations, []);

      const invalidPackageCases = [
        {
          label: "third-party runtime dependency",
          manifestOverrides: {
            dependencies: {
              "@open-hex/protocol-types": "workspace:*",
              "@open-hex/agent-prompts-and-memory": "workspace:*",
              lodash: "^4.17.21"
            }
          },
          browserSource: null
        },
        {
          label: "missing ./node export",
          manifestOverrides: {
            exports: {
              ".": { types: "./dist/browser/index.d.ts", import: "./dist/browser/index.js" }
            }
          },
          browserSource: null
        },
        {
          label: "non-optional wasm-bridge peerDependency",
          manifestOverrides: {
            peerDependenciesMeta: {}
          },
          browserSource: null
        },
        {
          label: "forbidden node:fs import in browser entrypoint",
          manifestOverrides: {},
          browserSource: 'import fs from "node:fs"; export const ok = Boolean(fs);\n'
        }
      ];

      for (let i = 0; i < invalidPackageCases.length; i += 1) {
        const invalidCase = invalidPackageCases[i];
        const caseDirectory = path.join(temporary.directoryPath, `invalid_pkg_${i}`);
        createSyntheticLintPackage(
          caseDirectory,
          invalidCase.manifestOverrides,
          invalidCase.browserSource
        );
        const report = lintPackage(caseDirectory);
        assert.equal(report.ok, false, invalidCase.label);
        assert.ok(report.violations.length > 0, invalidCase.label);
      }
    } finally {
      temporary.cleanup();
    }
  });
});
