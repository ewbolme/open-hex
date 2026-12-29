/**
 * Offline integration tests for `open-hex-cli run` and `open-hex-cli replay`
 * over real `open-hex-stdio-host` including `.openhex` loading, `.jsonl`
 * correlation logging, benchmark Exit `3`, and `CINV-3` canary redaction
 * (`design.md` §2.3.5; covers `G-6`, `INV-2`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { describe, test } from "node:test";
import { packScenarioDirToOpenHexBytes } from "../dist/node/index.js";
import { writeMinimalLandScenarioDirectory } from "./scenario_fixtures.js";
import {
  allocateLoopbackPort,
  assertNoSecretLeaked,
  createTemporaryDirectory,
  invokeCapturedCli,
  resolveBuiltStdioHostBinary
} from "./test_env_helpers.js";

/** G-6 & INV-2: run subcommand modes, archive loading, cancellation, and benchmark threshold Exit 3. */
describe("open-hex-cli run modes, archive loading, and benchmark Exit 3 (G-6, INV-2)", () => {
  /** Verifies --mode fallback is exempt from --max-fallback-rate 0 and persists a 2-turn verified session. */
  test("run --mode fallback exempts fallback_only_mode from --max-fallback-rate 0 and persists 2-turn session", async () => {
    const temporary = createTemporaryDirectory("cli-run-fallback");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const sessionPath = path.join(temporary.directoryPath, "fallback.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      const fallbackRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "2",
        "--max-fallback-rate", "0", "--session", sessionPath, "--replay-verify", "--engine-bin", engineBin
      ]);
      assert.equal(fallbackRun.exitCode, 0);
      assert.equal(fs.existsSync(sessionPath), true);
      const savedSession = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
      assert.equal(savedSession.session_version, "1.0");
      assert.ok(savedSession.checkpoints.length >= 2);
      assert.equal(savedSession.replayStream.filter((entry) => entry.kind === "end_turn").length, 2);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies --mode mock --json works from a packed .openhex file, writes .jsonl correlation logs, and reports turnsCompleted=2. */
  test("run --mode mock --json loads packed .openhex archives, writes .jsonl correlation logs, and verifies replay", async () => {
    const temporary = createTemporaryDirectory("cli-run-mock");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const packed = await packScenarioDirToOpenHexBytes(scenarioDirectory);
      assert.equal(packed.ok, true);
      const archivePath = path.join(temporary.directoryPath, "slice.openhex");
      fs.writeFileSync(archivePath, packed.value);

      const sessionPath = path.join(temporary.directoryPath, "mock.session.json");
      const logJsonlPath = path.join(temporary.directoryPath, "run.jsonl");
      const engineBin = resolveBuiltStdioHostBinary();

      const mockRun = await invokeCapturedCli([
        "run", "--scenario", archivePath, "--mode", "mock", "--turns", "2",
        "--session", sessionPath, "--log-jsonl", logJsonlPath, "--replay-verify",
        "--engine-bin", engineBin, "--json"
      ]);
      assert.equal(mockRun.exitCode, 0);
      const parsedSummary = JSON.parse(mockRun.stdoutText);
      assert.equal(parsedSummary.turnsCompleted, 2);
      assert.equal(fs.existsSync(logJsonlPath), true);
      const jsonlLines = fs.readFileSync(logJsonlPath, "utf8").trim().split(/\r?\n/).filter(Boolean);
      assert.ok(jsonlLines.length >= 1);
      assert.ok(JSON.parse(jsonlLines[0]).correlation);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies Exit 3 breach honors --max-fallback-rate precedence, sends resolved apiKeyEnv Bearer header, and scrubs all outputs. */
  test("exits 3 on benchmark threshold breach, resolves apiKeyEnv into Bearer auth, and scrubs secrets and baseUrl", async () => {
    const temporary = createTemporaryDirectory("cli-benchmark-scrub");
    const canarySecret = "sk-cli-canary-secret-445566";
    const receivedAuthHeaders = [];
    const mockPort = await allocateLoopbackPort();
    const failingUpstreamServer = http.createServer((request, response) => {
      receivedAuthHeaders.push(request.headers.authorization ?? "");
      response.writeHead(401, { "content-type": "application/json", connection: "close" });
      response.end(
        JSON.stringify({ error: `Unauthorized ${canarySecret} at http://127.0.0.1:${mockPort}/secret-gateway/v1` })
      );
    });
    await new Promise((resolve) => failingUpstreamServer.listen(mockPort, "127.0.0.1", resolve));

    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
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
          limits: { maxTransportRetries: 0, maxSemanticRetries: 0, benchmarkMaxFallbackRate: 1 }
        })
      );

      const cliRun = await invokeCapturedCli(
        [
          "run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", configPath,
          "--turns", "1", "--max-fallback-rate", "0.1", "--session", sessionPath,
          "--log-jsonl", logJsonlPath, "--engine-bin", resolveBuiltStdioHostBinary()
        ],
        { env: { OPENHEX_TEST_CANARY_KEY: canarySecret } }
      );
      assert.equal(cliRun.exitCode, 3);
      assert.equal(receivedAuthHeaders.includes(`Bearer ${canarySecret}`), true);
      assert.equal(fs.existsSync(logJsonlPath), true);
      assert.equal(fs.existsSync(sessionPath), true);

      const logText = fs.readFileSync(logJsonlPath, "utf8");
      const sessionText = fs.readFileSync(sessionPath, "utf8");
      assert.ok(logText.trim().length > 0);
      assert.ok(sessionText.trim().length > 0);
      assertNoSecretLeaked("CLI Exit 3 outputs and logs", [cliRun.stdoutText, cliRun.stderrText, logText, sessionText].join("\n"), [
        canarySecret,
        providerBaseUrl,
        `127.0.0.1:${mockPort}`
      ]);
    } finally {
      failingUpstreamServer.closeAllConnections();
      await new Promise((resolve) => failingUpstreamServer.close(resolve));
      temporary.cleanup();
    }
  });

  /** Verifies cooperative AbortSignal cancellation exits 1 and unavailable --engine wasm fails closed with Exit 1. */
  test("exits 1 cleanly on pre-aborted run signal and unavailable --engine wasm bridge", async () => {
    const temporary = createTemporaryDirectory("cli-run-abort-wasm");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const abortController = new AbortController();
      abortController.abort();
      const abortedRun = await invokeCapturedCli(
        ["run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "1", "--engine-bin", resolveBuiltStdioHostBinary()],
        { signal: abortController.signal }
      );
      assert.equal(abortedRun.exitCode, 1);

      const wasmRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "1", "--engine", "wasm"
      ]);
      assert.equal(wasmRun.exitCode, 1);
    } finally {
      temporary.cleanup();
    }
  });
});

/** G-6 & INV-2: replay hash parity and fail-closed CliSessionFile integrity checks. */
describe("open-hex-cli replay parity and session integrity (G-6, INV-2)", () => {
  /** Verifies replay exits 0 on valid sessions, Exit 1 on divergent checkpoint hashes, and Exit 2 on schema/credential violations. */
  test("verifies valid replay Exit 0, divergent checkpoint Exit 1, and session integrity violations Exit 2", async () => {
    const temporary = createTemporaryDirectory("cli-replay");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const validSessionPath = path.join(temporary.directoryPath, "valid.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      assert.equal(
        (
          await invokeCapturedCli([
            "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "2",
            "--session", validSessionPath, "--engine-bin", engineBin
          ])
        ).exitCode,
        0
      );
      assert.equal(
        (await invokeCapturedCli(["replay", "--session", validSessionPath, "--engine-bin", engineBin])).exitCode,
        0
      );

      const validSession = JSON.parse(fs.readFileSync(validSessionPath, "utf8"));
      const divergentPath = path.join(temporary.directoryPath, "divergent.session.json");
      const divergentSession = structuredClone(validSession);
      divergentSession.checkpoints[0].stateHash = "0".repeat(64);
      fs.writeFileSync(divergentPath, JSON.stringify(divergentSession));
      assert.equal(
        (await invokeCapturedCli(["replay", "--session", divergentPath, "--engine-bin", engineBin])).exitCode,
        1
      );

      const integrityCases = [
        { label: "forbidden apiKey", content: JSON.stringify({ ...validSession, apiKey: "secret" }) },
        { label: "unknown top-level key", content: JSON.stringify({ ...validSession, unexpectedKey: 1 }) },
        { label: "wrong session_version", content: JSON.stringify({ ...validSession, session_version: "0.9" }) },
        { label: "wrong protocol_abi_version", content: JSON.stringify({ ...validSession, protocol_abi_version: "0".repeat(64) }) },
        { label: "wrong scenario_bundle_hash", content: JSON.stringify({ ...validSession, scenario_bundle_hash: "f".repeat(64) }) },
        {
          label: "non-increasing checkpoint indexes",
          content: JSON.stringify({
            ...validSession,
            checkpoints: [
              { afterStreamIndex: 1, stateHash: validSession.checkpoints[0].stateHash },
              { afterStreamIndex: 0, stateHash: validSession.checkpoints[0].stateHash }
            ]
          })
        },
        { label: "malformed JSON non-reflecting", content: "{MALFORMED_SESSION_CANARY_8877" }
      ];
      for (let i = 0; i < integrityCases.length; i += 1) {
        const integrityCase = integrityCases[i];
        const casePath = path.join(temporary.directoryPath, `integrity_${i}.session.json`);
        fs.writeFileSync(casePath, integrityCase.content, "utf8");
        const replayRun = await invokeCapturedCli(["replay", "--session", casePath, "--engine-bin", engineBin]);
        assert.equal(replayRun.exitCode, 2, integrityCase.label);
        assertNoSecretLeaked(integrityCase.label, replayRun.stderrText, ["MALFORMED_SESSION_CANARY_8877"]);
      }
    } finally {
      temporary.cleanup();
    }
  });
});
