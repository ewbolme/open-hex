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
import {
  createEmptyStrategicMemoryBank,
  sealMemoryEnvelope
} from "../../agent-prompts-and-memory/dist/index.js";
import { tryCreateDirectoryLink } from "./test_env_helpers.js";
import { resolveCliPath } from "../dist/node/cli_runtime.js";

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

/** Code Critic regressions: deep credential guard, mock/fallback configs, log errors, rate parity, version objects, and session hardening. */
describe("open-hex-cli run and replay Code Critic regressions (CODE-002, CODE-007, CODE-039, CODE-040, CODE-044, CODE-045, CODE-047, CODE-048)", () => {
  /** CODE-002: Verifies CliSessionFile embedding apiKey at JSON nesting depth 35 fails closed with Exit Code 2. */
  test("rejects CliSessionFile containing apiKey nested at JSON depth 35 with Exit Code 2", async () => {
    const temporary = createTemporaryDirectory("cli-code002");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const validSessionPath = path.join(temporary.directoryPath, "valid.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      assert.equal(
        (
          await invokeCapturedCli([
            "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "1",
            "--session", validSessionPath, "--engine-bin", engineBin
          ])
        ).exitCode,
        0
      );

      let deepPayload = { apiKey: "sk-deep-nested-bypass-canary" };
      for (let depth = 0; depth < 35; depth += 1) {
        deepPayload = { nested: deepPayload };
      }
      const validSession = JSON.parse(fs.readFileSync(validSessionPath, "utf8"));
      const deepSessionPath = path.join(temporary.directoryPath, "deep_secret.session.json");
      fs.writeFileSync(
        deepSessionPath,
        JSON.stringify({ ...validSession, sealedMemories: { uk: deepPayload } }),
        "utf8"
      );

      const deepReplayRun = await invokeCapturedCli(["replay", "--session", deepSessionPath, "--engine-bin", engineBin]);
      assert.equal(deepReplayRun.exitCode, 2);

      const neighborReplayRun = await invokeCapturedCli(["replay", "--session", validSessionPath, "--engine-bin", engineBin]);
      assert.equal(neighborReplayRun.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-007: Verifies run --mode mock --config and --mode fallback --config succeed with openai_compatible configs. */
  test("runs --mode mock and --mode fallback cleanly against a config declaring an openai_compatible provider profile", async () => {
    const temporary = createTemporaryDirectory("cli-code007");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const configPath = path.join(temporary.directoryPath, "openai_runtime.config.json");
      const engineBin = resolveBuiltStdioHostBinary();
      fs.writeFileSync(
        configPath,
        JSON.stringify({
          config_version: "1.0",
          providers: {
            openai_primary: {
              providerId: "openai_primary",
              kind: "openai_compatible",
              baseUrl: "https://api.openai.com/v1",
              defaultModel: "gpt-4o",
              apiKey: "sk-offline-mock-override-key"
            }
          },
          powerProviderMap: { uk: "openai_primary", germany: "openai_primary" }
        })
      );

      const mockRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "mock", "--config", configPath,
        "--turns", "1", "--engine-bin", engineBin
      ]);
      assert.equal(mockRun.exitCode, 0);

      const fallbackRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--config", configPath,
        "--turns", "1", "--engine-bin", engineBin
      ]);
      assert.equal(fallbackRun.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-039 & CODE-040: Verifies unwritable directory path passed to --log-jsonl exits 1 cleanly without Argument error. */
  test("exits 1 without Argument error when --log-jsonl points to an existing directory while valid log file succeeds", async () => {
    const temporary = createTemporaryDirectory("cli-code039-040");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const existingLogDirectory = path.join(temporary.directoryPath, "existing_dir");
      fs.mkdirSync(existingLogDirectory, { recursive: true });
      const engineBin = resolveBuiltStdioHostBinary();

      const directoryLogRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "mock", "--turns", "1",
        "--log-jsonl", existingLogDirectory, "--engine-bin", engineBin
      ]);
      assert.equal(directoryLogRun.exitCode, 1);
      assert.equal(directoryLogRun.stderrText.includes("Argument error"), false, directoryLogRun.stderrText);

      const regularLogPath = path.join(temporary.directoryPath, "valid_run.jsonl");
      const regularLogRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "mock", "--turns", "1",
        "--log-jsonl", regularLogPath, "--engine-bin", engineBin
      ]);
      assert.equal(regularLogRun.exitCode, 0);
      assert.equal(fs.existsSync(regularLogPath), true);
    } finally {
      temporary.cleanup();
    }
  });

  /** Builds a Cut-6-valid Stage 2 or Stage 3 payload for UK in the minimal land scenario. */
  function buildUkRateTestPayload(header) {
    if (header.archetype === "intelligence_office") {
      return {
        side_id: "allies",
        major_power_id: "uk",
        role_id: header.role_id,
        turn: header.turn,
        strategic_intel_summary: "Baseline observation.",
        estimated_enemy_spare_resources: "Unknown.",
        inferred_enemy_priorities: ["Defend"],
        estimated_whereabouts: [],
        sector_assessments: [],
        sector_briefs: [
          {
            theater_command_id: "uk_theater_west",
            threat_summary: "Quiet.",
            priority_targets: [],
            suspected_enemy_intent: "Hold."
          }
        ]
      };
    }
    if (header.archetype === "civilian_leadership") {
      return {
        side_id: "allies",
        major_power_id: "uk",
        role_id: header.role_id,
        turn: header.turn,
        strategic_actions: [],
        policy_summary: "Steady.",
        industrial_outlook: "Steady.",
        strategic_notes: []
      };
    }
    if (header.archetype === "high_command") {
      return {
        side_id: "allies",
        major_power_id: "uk",
        role_id: header.role_id,
        turn: header.turn,
        strategic_actions: [],
        standing_directives: {
          national_intent: "Hold west.",
          theater_directives: [
            {
              theater_command_id: "uk_theater_west",
              posture_guidance: "defensive",
              priority: 5,
              objectives_summary: "Hold.",
              constraints: []
            }
          ]
        },
        strategic_notes: []
      };
    }
    return {
      side_id: "allies",
      major_power_id: "uk",
      theater_command_id: "uk_theater_west",
      role_id: header.role_id,
      turn: header.turn,
      plan_bundle: {
        operational: {
          major_power_id: "uk",
          theater_command_id: "uk_theater_west",
          role_id: header.role_id,
          turn: header.turn,
          posture: "defensive",
          objectives: [],
          notes: "Hold."
        },
        air: null,
        naval: null
      },
      commander_summary: "Holding."
    };
  }

  /** CODE-044: Verifies empty or whitespace --max-fallback-rate exits 2 while numeric 0.50 succeeds. */
  test("rejects empty or whitespace --max-fallback-rate with Exit 2 while accepting numeric values", async () => {
    const temporary = createTemporaryDirectory("cli-code044-empty");
    try {
      const engineBin = resolveBuiltStdioHostBinary();
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      for (const blankRate of ["", "   "]) {
        const blankRun = await invokeCapturedCli([
          "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "1",
          "--max-fallback-rate", blankRate, "--engine-bin", engineBin
        ]);
        assert.equal(blankRun.exitCode, 2, JSON.stringify(blankRate));
      }

      const validNeighbor = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "1",
        "--max-fallback-rate", "0.50", "--engine-bin", engineBin
      ]);
      assert.equal(validNeighbor.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-044: Verifies --max-fallback-rate 0.80 --json overrides config benchmarkMaxFallbackRate in JSON output. */
  test("reflects CLI --max-fallback-rate 0.80 override in --json benchmarkInvalidated output", async () => {
    const temporary = createTemporaryDirectory("cli-code044-json");
    const engineBin = resolveBuiltStdioHostBinary();
    const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
    const mockPort = await allocateLoopbackPort();
    const partialRefusalServer = http.createServer((request, response) => {
      const chunks = [];
      request.on("data", (chunk) => chunks.push(chunk));
      request.on("end", () => {
        const parsedBody = JSON.parse(Buffer.concat(chunks).toString("utf8"));
        const header = JSON.parse(parsedBody.messages[1].content.split("\n")[1]).header;
        if (header.phase === "report") {
          response.writeHead(200, { "content-type": "application/json", connection: "close" });
          response.end(
            JSON.stringify({
              model: parsedBody.model,
              choices: [{ finish_reason: "content_filter", message: { content: "" } }]
            })
          );
          return;
        }
        const payload = buildUkRateTestPayload(header);
        response.writeHead(200, { "content-type": "application/json", connection: "close" });
        response.end(
          JSON.stringify({
            model: parsedBody.model,
            choices: [{ finish_reason: "stop", message: { content: JSON.stringify(payload) } }],
            usage: { prompt_tokens: 100, completion_tokens: 40 }
          })
        );
      });
    });
    await new Promise((resolve) => partialRefusalServer.listen(mockPort, "127.0.0.1", resolve));

    try {
      const configPath = path.join(temporary.directoryPath, "rate_override.config.json");
      fs.writeFileSync(
        configPath,
        JSON.stringify({
          config_version: "1.0",
          providers: {
            local_mock: {
              providerId: "local_mock",
              kind: "openai_compatible",
              baseUrl: `http://127.0.0.1:${mockPort}/v1`,
              defaultModel: "mock-model"
            }
          },
          powerProviderMap: { uk: "local_mock" },
          limits: { maxTransportRetries: 0, maxSemanticRetries: 0, benchmarkMaxFallbackRate: 0.1 }
        })
      );

      const overrideRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", configPath,
        "--turns", "1", "--max-fallback-rate", "0.80", "--json", "--engine-bin", engineBin
      ]);
      assert.equal(overrideRun.exitCode, 0);
      const parsedSummary = JSON.parse(overrideRun.stdoutText);
      assert.ok(parsedSummary.fallbackSummary.fallbackRate > 0.1);
      assert.ok(parsedSummary.fallbackSummary.fallbackRate < 0.8);
      assert.equal(parsedSummary.fallbackSummary.benchmarkInvalidated, false);
    } finally {
      partialRefusalServer.closeAllConnections();
      await new Promise((resolve) => partialRefusalServer.close(resolve));
      temporary.cleanup();
    }
  });

  /** CODE-045: Verifies non-primitive config_version and session_version objects fail cleanly with Exit 2 and no TypeError. */
  test("handles non-primitive config_version and session_version objects with Exit 2 without TypeError", async () => {
    const temporary = createTemporaryDirectory("cli-code045");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const engineBin = resolveBuiltStdioHostBinary();
      const nonPrimitiveRuntimeConfigPath = path.join(temporary.directoryPath, "bad_runtime_version.json");
      const nonPrimitiveLauncherConfigPath = path.join(temporary.directoryPath, "bad_launcher_version.json");
      const nonPrimitiveSessionPath = path.join(temporary.directoryPath, "bad_session_version.json");

      fs.writeFileSync(nonPrimitiveRuntimeConfigPath, JSON.stringify({ config_version: { toString: 1 } }), "utf8");
      fs.writeFileSync(nonPrimitiveLauncherConfigPath, JSON.stringify({ config_version: { toString: 1 } }), "utf8");
      fs.writeFileSync(nonPrimitiveSessionPath, JSON.stringify({ session_version: { toString: 1 } }), "utf8");

      const versionCases = [
        {
          label: "runtime config_version object",
          argumentsList: ["run", "--scenario", scenarioDirectory, "--mode", "llm", "--config", nonPrimitiveRuntimeConfigPath, "--engine-bin", engineBin]
        },
        {
          label: "launcher config_version object",
          argumentsList: ["serve", "--config", nonPrimitiveLauncherConfigPath]
        },
        {
          label: "session_version object",
          argumentsList: ["replay", "--session", nonPrimitiveSessionPath, "--engine-bin", engineBin]
        }
      ];
      for (const versionCase of versionCases) {
        const cliRun = await invokeCapturedCli(versionCase.argumentsList);
        assert.equal(cliRun.exitCode, 2, versionCase.label);
        assert.equal(cliRun.stderrText.includes("Cannot convert object to primitive"), false, versionCase.label);
        assert.equal(cliRun.stderrText.includes("Argument error"), false, versionCase.label);
      }

      const validNeighbor = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "1", "--engine-bin", engineBin
      ]);
      assert.equal(validNeighbor.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-047 & CODE-048: Verifies tampered/cross-faction sealedMemories/priorTheaterPlans and extra scenarioSource keys exit 2. */
  test("rejects tampered or cross-faction sealedMemories/priorTheaterPlans and extra scenarioSource keys with Exit 2", async () => {
    const temporary = createTemporaryDirectory("cli-code047-048");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const validSessionPath = path.join(temporary.directoryPath, "valid.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      assert.equal(
        (
          await invokeCapturedCli([
            "run", "--scenario", scenarioDirectory, "--mode", "fallback", "--turns", "1",
            "--session", validSessionPath, "--engine-bin", engineBin
          ])
        ).exitCode,
        0
      );
      const validSession = JSON.parse(fs.readFileSync(validSessionPath, "utf8"));

      const tamperedCases = [
        {
          label: "extra key on scenarioSource (CODE-048)",
          session: {
            ...validSession,
            scenarioSource: { ...validSession.scenarioSource, unexpectedSourceKey: true }
          }
        },
        {
          label: "unknown key inside sealedMemories power entry (CODE-047)",
          session: {
            ...validSession,
            sealedMemories: {
              uk: {
                intelEnvelope: null,
                strategicEnvelope: null,
                priorTheaterPlans: {},
                injectedExtraField: "forged"
              }
            }
          }
        },
        {
          label: "cross-faction major_power_id inside priorTheaterPlans (CODE-047)",
          session: {
            ...validSession,
            sealedMemories: {
              uk: {
                intelEnvelope: null,
                strategicEnvelope: null,
                priorTheaterPlans: {
                  uk_theater_west: {
                    operational: {
                      major_power_id: "germany",
                      theater_command_id: "uk_theater_west",
                      role_id: "theater_west",
                      turn: 1,
                      posture: "defensive",
                      objectives: [],
                      notes: "Cross-faction poison."
                    },
                    air: null,
                    naval: null
                  }
                }
              }
            }
          }
        },
        {
          label: "mismatched theater_command_id inside priorTheaterPlans (CODE-047)",
          session: {
            ...validSession,
            sealedMemories: {
              uk: {
                intelEnvelope: null,
                strategicEnvelope: null,
                priorTheaterPlans: {
                  uk_theater_west: {
                    operational: {
                      major_power_id: "uk",
                      theater_command_id: "wrong_theater_id",
                      role_id: "theater_west",
                      turn: 1,
                      posture: "defensive",
                      objectives: [],
                      notes: "Mismatched theater."
                    },
                    air: null,
                    naval: null
                  }
                }
              }
            }
          }
        }
      ];

      for (let i = 0; i < tamperedCases.length; i += 1) {
        const tamperedCase = tamperedCases[i];
        const casePath = path.join(temporary.directoryPath, `tampered_session_${i}.json`);
        fs.writeFileSync(casePath, JSON.stringify(tamperedCase.session), "utf8");
        const replayRun = await invokeCapturedCli(["replay", "--session", casePath, "--engine-bin", engineBin]);
        assert.equal(replayRun.exitCode, 2, tamperedCase.label);
      }

      const validNeighbor = await invokeCapturedCli(["replay", "--session", validSessionPath, "--engine-bin", engineBin]);
      assert.equal(validNeighbor.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });
});

/** Repair Round 2 regressions (G-6, INV-2, CODE-006, CODE-012): trailing-separator symlinked scenarios and deep session validation branches. */
describe("open-hex-cli Repair Round 2 regressions (CODE-006, CODE-012)", () => {
  /** CODE-006: Verifies symlink/junction scenario paths with trailing slash or /. exit 2 with SCENARIO_ARCHIVE_ERROR while real directories exit 0. */
  test("rejects symlinked scenario directories including trailing slash and /. variants with Exit 2 SCENARIO_ARCHIVE_ERROR", async () => {
    const temporary = createTemporaryDirectory("cli-code006");
    try {
      const realScenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "real_scenario")
      );
      const linkedScenarioDirectory = path.join(temporary.directoryPath, "linked_scenario");
      const engineBin = resolveBuiltStdioHostBinary();

      const canonicalRealPath = path.resolve(realScenarioDirectory);
      const trailingNormalizationVariants = [
        `${realScenarioDirectory}/`,
        `${realScenarioDirectory}/.`,
        ...(path.sep !== "/"
          ? [`${realScenarioDirectory}${path.sep}`, `${realScenarioDirectory}${path.sep}.`]
          : [])
      ];
      for (const candidatePath of trailingNormalizationVariants) {
        assert.equal(
          resolveCliPath(temporary.directoryPath, candidatePath),
          canonicalRealPath,
          candidatePath
        );
      }

      if (tryCreateDirectoryLink(realScenarioDirectory, linkedScenarioDirectory)) {
        const symlinkVariants = [
          linkedScenarioDirectory,
          `${linkedScenarioDirectory}/`,
          `${linkedScenarioDirectory}/.`,
          ...(path.sep !== "/"
            ? [`${linkedScenarioDirectory}${path.sep}`, `${linkedScenarioDirectory}${path.sep}.`]
            : [])
        ];
        for (const candidatePath of symlinkVariants) {
          const inspectRun = await invokeCapturedCli([
            "inspect", "--scenario", candidatePath, "--side", "allies", "--engine-bin", engineBin, "--json"
          ]);
          assert.equal(inspectRun.exitCode, 2, candidatePath);
          assert.equal(
            inspectRun.stderrText.includes("SCENARIO_ARCHIVE_ERROR"),
            true,
            `${candidatePath}: ${inspectRun.stderrText}`
          );
        }
      }

      const validNeighbor = await invokeCapturedCli([
        "inspect", "--scenario", realScenarioDirectory, "--side", "allies", "--engine-bin", engineBin, "--json"
      ]);
      assert.equal(validNeighbor.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-012: Verifies negative branches of validateScopedMemoryEnvelope, validateStaffDispatches, and validateRoleTelemetry exit 2 while valid session exits 0. */
  test("rejects invalid sealedMemories envelopes, staffDispatches, and roleTelemetry branches with Exit 2", async () => {
    const temporary = createTemporaryDirectory("cli-code012");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const validSessionPath = path.join(temporary.directoryPath, "valid_mock.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      const mockRun = await invokeCapturedCli([
        "run", "--scenario", scenarioDirectory, "--mode", "mock", "--turns", "1",
        "--session", validSessionPath, "--engine-bin", engineBin
      ]);
      assert.equal(mockRun.exitCode, 0);

      const validSession = JSON.parse(fs.readFileSync(validSessionPath, "utf8"));
      assert.ok(validSession.sealedMemories.uk.intelEnvelope !== null);
      assert.ok(validSession.staffDispatches.length >= 1);
      assert.ok(validSession.roleTelemetry.length >= 1);

      const foreignPowerBank = createEmptyStrategicMemoryBank("axis", "germany", 0);
      const wrongSideBank = createEmptyStrategicMemoryBank("axis", "uk", 0);
      assert.equal(foreignPowerBank.ok && wrongSideBank.ok, true);
      const foreignPowerEnvelope = sealMemoryEnvelope(foreignPowerBank.value, 0);
      const wrongSideEnvelope = sealMemoryEnvelope(wrongSideBank.value, 0);
      assert.equal(foreignPowerEnvelope.ok && wrongSideEnvelope.ok, true);

      const negativeBranchCases = [
        {
          label: "swapped bank_kind on sealedMemories.uk.strategicEnvelope",
          mutate(sessionClone) {
            sessionClone.sealedMemories.uk.strategicEnvelope = structuredClone(
              sessionClone.sealedMemories.uk.intelEnvelope
            );
          }
        },
        {
          label: "cross-faction major_power_id mismatch inside sealedMemories.uk.strategicEnvelope",
          mutate(sessionClone) {
            sessionClone.sealedMemories.uk.strategicEnvelope = foreignPowerEnvelope.value;
          }
        },
        {
          label: "side_id mismatch inside sealedMemories.uk.strategicEnvelope",
          mutate(sessionClone) {
            sessionClone.sealedMemories.uk.strategicEnvelope = wrongSideEnvelope.value;
          }
        },
        {
          label: "extra unexpected key inside staffDispatches entry",
          mutate(sessionClone) {
            sessionClone.staffDispatches[0] = {
              ...sessionClone.staffDispatches[0],
              unexpectedDispatchKey: true
            };
          }
        },
        {
          label: "invalid fallbackCause inside roleTelemetry entry",
          mutate(sessionClone) {
            sessionClone.roleTelemetry[0] = {
              ...sessionClone.roleTelemetry[0],
              fallbackCause: "invented_fallback_cause"
            };
          }
        },
        {
          label: "non-hex schemaHash inside roleTelemetry entry",
          mutate(sessionClone) {
            sessionClone.roleTelemetry[0] = {
              ...sessionClone.roleTelemetry[0],
              schemaHash: "not-a-valid-hex-digest"
            };
          }
        },
        {
          label: "negative latencyMs inside roleTelemetry entry",
          mutate(sessionClone) {
            sessionClone.roleTelemetry[0] = {
              ...sessionClone.roleTelemetry[0],
              latencyMs: -10
            };
          }
        }
      ];

      for (let i = 0; i < negativeBranchCases.length; i += 1) {
        const branchCase = negativeBranchCases[i];
        const mutatedSession = structuredClone(validSession);
        branchCase.mutate(mutatedSession);
        const casePath = path.join(temporary.directoryPath, `code012_${i}.session.json`);
        fs.writeFileSync(casePath, JSON.stringify(mutatedSession), "utf8");
        const replayRun = await invokeCapturedCli(["replay", "--session", casePath, "--engine-bin", engineBin]);
        assert.equal(replayRun.exitCode, 2, branchCase.label);
        assert.equal(
          replayRun.stderrText.includes("Session error:"),
          true,
          `${branchCase.label}: ${replayRun.stderrText}`
        );
      }

      const validNeighbor = await invokeCapturedCli([
        "replay", "--session", validSessionPath, "--engine-bin", engineBin
      ]);
      assert.equal(validNeighbor.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });
});
