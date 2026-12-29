/**
 * Offline integration tests for `open-hex-cli serve` lifecycle, config overrides,
 * Exit `4` port conflicts, unmasked `apiKeyEnv` validation, and Exit `2` CLI flag
 * conflict validation (`design.md` §2.3.5; covers `G-6`, `INV-2`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { describe, test } from "node:test";
import {
  LEGAL_UK_GROUND_MOVE_ACTION,
  writeMinimalLandScenarioDirectory
} from "./scenario_fixtures.js";
import {
  allocateLoopbackPort,
  assertNoSecretLeaked,
  createTemporaryDirectory,
  invokeCapturedCli,
  resolveBuiltStdioHostBinary
} from "./test_env_helpers.js";

/** Creates a valid non-secret `LocalLauncherConfig` payload for `serve --config` tests. */
function createLocalLauncherConfig(overrides = {}) {
  return {
    config_version: "1.0",
    port: 41731,
    callTimeoutMs: 30_000,
    proxyMaxRequestBytes: 2_097_152,
    proxyMaxResponseBytes: 2_097_152,
    ...overrides
  };
}

/** G-6 & INV-2: serve lifecycle, config overrides, Exit 4 bind conflicts, and credential rejection. */
describe("open-hex-cli serve lifecycle, config overrides, and errors (G-6, INV-2)", () => {
  /** Verifies serve prints bound URL, respects --config + CLI --port override, and exits 0 deterministically on signal abort. */
  test("serve binds with --config overridden by --port and exits 0 deterministically on signal abort", async () => {
    const temporary = createTemporaryDirectory("cli-serve-ok");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const configPort = await allocateLoopbackPort();
      const overridePort = await allocateLoopbackPort();
      const configPath = path.join(temporary.directoryPath, "launcher.json");
      fs.writeFileSync(configPath, JSON.stringify(createLocalLauncherConfig({ port: configPort })));

      const abortController = new AbortController();
      const safetyTimer = setTimeout(() => abortController.abort(), 5_000);
      let serveOutcome;
      try {
        serveOutcome = await invokeCapturedCli(
          ["serve", "--config", configPath, "--port", String(overridePort), "--scenario-dir", scenarioDirectory],
          {
            signal: abortController.signal,
            onStdoutLine(line) {
              if (line.includes(`http://127.0.0.1:${overridePort}`)) {
                abortController.abort();
              }
            }
          }
        );
      } finally {
        clearTimeout(safetyTimer);
      }
      assert.equal(serveOutcome.exitCode, 0);
      assert.equal(serveOutcome.stdoutText.includes(`http://127.0.0.1:${overridePort}`), true);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies serve exits 4 on EADDRINUSE and exits 2 on credential keys, providers, or malformed JSON in --config. */
  test("serve exits 4 on EADDRINUSE and exits 2 on forbidden credential keys, providers, or malformed JSON config", async () => {
    const temporary = createTemporaryDirectory("cli-serve-errors");
    const occupiedPort = await allocateLoopbackPort();
    const blocker = http.createServer((_request, response) => response.end("busy"));
    await new Promise((resolve) => blocker.listen(occupiedPort, "127.0.0.1", resolve));
    try {
      const conflictRun = await invokeCapturedCli(["serve", "--port", String(occupiedPort)]);
      assert.equal(conflictRun.exitCode, 4);

      const badLauncherConfigs = [
        { label: "apiKey forbidden in launcher config", content: JSON.stringify({ ...createLocalLauncherConfig(), apiKey: "forbidden" }) },
        { label: "baseUrl forbidden in launcher config", content: JSON.stringify({ ...createLocalLauncherConfig(), baseUrl: "https://api.openai.com/v1" }) },
        { label: "providers forbidden in launcher config", content: JSON.stringify({ ...createLocalLauncherConfig(), providers: {} }) },
        { label: "malformed JSON non-reflecting", content: "{MALFORMED_LAUNCHER_CANARY_5544" }
      ];
      for (let i = 0; i < badLauncherConfigs.length; i += 1) {
        const configCase = badLauncherConfigs[i];
        const configPath = path.join(temporary.directoryPath, `bad_serve_${i}.json`);
        fs.writeFileSync(configPath, configCase.content, "utf8");
        const badConfigRun = await invokeCapturedCli(["serve", "--config", configPath]);
        assert.equal(badConfigRun.exitCode, 2, configCase.label);
        assertNoSecretLeaked(configCase.label, badConfigRun.stderrText, ["MALFORMED_LAUNCHER_CANARY_5544"]);
      }
    } finally {
      blocker.closeAllConnections();
      await new Promise((resolve) => blocker.close(resolve));
      temporary.cleanup();
    }
  });
});

/** G-6 & INV-2: unmasked loopback apiKeyEnv validation and CLI flag-conflict Exit 2 matrix. */
describe("open-hex-cli unmasked apiKeyEnv and flag-conflict matrix (G-6, INV-2)", () => {
  /** Verifies Node CLI rejects unset, empty-string, and invalid-syntax apiKeyEnv even on loopback profiles. */
  test("rejects unset, empty-string, and invalid-syntax apiKeyEnv with Exit 2 even on loopback profiles", async () => {
    const temporary = createTemporaryDirectory("cli-apikeyenv");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const engineBin = resolveBuiltStdioHostBinary();
      const apiKeyEnvCases = [
        { label: "unset apiKeyEnv on loopback", apiKeyEnv: "UNSET_LOOPBACK_KEY", env: {} },
        { label: "empty-string apiKeyEnv on loopback", apiKeyEnv: "EMPTY_LOOPBACK_KEY", env: { EMPTY_LOOPBACK_KEY: "" } },
        { label: "invalid apiKeyEnv identifier syntax", apiKeyEnv: "123-BAD", env: { "123-BAD": "value" } }
      ];
      for (let i = 0; i < apiKeyEnvCases.length; i += 1) {
        const envCase = apiKeyEnvCases[i];
        const configPath = path.join(temporary.directoryPath, `loopback_env_${i}.json`);
        fs.writeFileSync(
          configPath,
          JSON.stringify({
            config_version: "1.0",
            providers: {
              local_ollama: {
                providerId: "local_ollama",
                kind: "openai_compatible",
                baseUrl: "http://127.0.0.1:11434/v1",
                defaultModel: "gpt-4o",
                apiKeyEnv: envCase.apiKeyEnv
              }
            },
            powerProviderMap: { uk: "local_ollama" }
          })
        );
        const cliRun = await invokeCapturedCli(
          ["run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", configPath, "--engine-bin", engineBin],
          { env: envCase.env }
        );
        assert.equal(cliRun.exitCode, 2, envCase.label);
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies unmasked subcommand flag conflicts, Node-mode proxyUrl, invalid config_version, and unknown flags exit 2. */
  test("exits 2 on unmasked flag conflicts against a valid session, Node proxyUrl, bad config_version, and unknown flags", async () => {
    const temporary = createTemporaryDirectory("cli-flag-conflicts");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const validSessionPath = path.join(temporary.directoryPath, "valid.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      // Seed validSessionPath with a real CliSessionFile so step flag-conflict checks are unmasked.
      assert.equal(
        (
          await invokeCapturedCli([
            "step", "--scenario", scenarioDirectory, "--session", validSessionPath,
            "--end-turn", "--engine-bin", engineBin
          ])
        ).exitCode,
        0
      );

      const proxyUrlConfigPath = path.join(temporary.directoryPath, "proxy_node.json");
      fs.writeFileSync(
        proxyUrlConfigPath,
        JSON.stringify({
          config_version: "1.0",
          proxyUrl: "/api/llm/proxy",
          providers: { mock_primary: { providerId: "mock_primary", kind: "mock", baseUrl: "https://mock.openhex.invalid/v1", defaultModel: "mock" } },
          powerProviderMap: { uk: "mock_primary" }
        })
      );
      const badVersionConfigPath = path.join(temporary.directoryPath, "bad_version.json");
      fs.writeFileSync(badVersionConfigPath, JSON.stringify({ config_version: "0.9" }));
      const archiveStubPath = path.join(temporary.directoryPath, "stub.openhex");
      fs.writeFileSync(archiveStubPath, "PK\x03\x04");

      const conflictCases = [
        { label: "run --turns 0", argumentsList: ["run", "--scenario", scenarioDirectory, "--turns", "0"] },
        { label: "inspect --scenario and --session", argumentsList: ["inspect", "--scenario", scenarioDirectory, "--session", validSessionPath] },
        { label: "step --scenario with existing valid --session", argumentsList: ["step", "--scenario", scenarioDirectory, "--session", validSessionPath, "--end-turn", "--engine-bin", engineBin] },
        { label: "step --seed with existing valid --session", argumentsList: ["step", "--session", validSessionPath, "--seed", "0000000000000001", "--end-turn", "--engine-bin", engineBin] },
        {
          label: "step legal --action-json and --run-llm-turn",
          argumentsList: ["step", "--session", validSessionPath, "--action-json", JSON.stringify(LEGAL_UK_GROUND_MOVE_ACTION), "--run-llm-turn", "--engine-bin", engineBin]
        },
        { label: "step --run-llm-turn and --end-turn", argumentsList: ["step", "--session", validSessionPath, "--run-llm-turn", "--end-turn", "--engine-bin", engineBin] },
        { label: "serve --scenario-dir and --scenario-archive", argumentsList: ["serve", "--scenario-dir", scenarioDirectory, "--scenario-archive", archiveStubPath] },
        { label: "serve missing explicit --web-dist", argumentsList: ["serve", "--web-dist", path.join(temporary.directoryPath, "missing_web")] },
        { label: "run --mode llm with browser proxyUrl", argumentsList: ["run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", proxyUrlConfigPath] },
        { label: "incompatible config_version", argumentsList: ["run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", badVersionConfigPath] },
        { label: "unknown CLI flag", argumentsList: ["inspect", "--scenario", scenarioDirectory, "--nonexistent-flag"] }
      ];

      for (const conflictCase of conflictCases) {
        const cliRun = await invokeCapturedCli(conflictCase.argumentsList, { env: {} });
        assert.equal(cliRun.exitCode, 2, `${conflictCase.label}: got exit ${cliRun.exitCode}`);
      }
    } finally {
      temporary.cleanup();
    }
  });
});
