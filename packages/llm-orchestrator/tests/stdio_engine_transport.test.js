/**
 * Offline unit and real-subprocess integration tests for `resolveStdioHostBinary`
 * and `createStdioEngineTransport` (`design.md` §2.3.4; covers `G-5`, `INV-7`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";
import {
  MAX_OPENHEX_BASE64_DECODED_BYTES,
  MAX_STDIO_LINE_BYTES
} from "../dist/browser/index.js";
import {
  createStdioEngineTransport,
  packScenarioDirToOpenHexBytes,
  resolveStdioHostBinary
} from "../dist/node/index.js";
import { createEngineStateSummaryFixture } from "./coordinator_fixtures.js";
import {
  DEFAULT_MATCH_SEED,
  ILLEGAL_UK_GROUND_MOVE_ACTION,
  LEGAL_UK_GROUND_MOVE_ACTION,
  writeMinimalLandScenarioDirectory
} from "./scenario_fixtures.js";
import {
  createTemporaryDirectory,
  resolveBuiltStdioHostBinary
} from "./test_env_helpers.js";

/** Writes a standalone ESM fake stdio host executed directly via `engineArgs: [scriptPath]`. */
function writeFakeStdioHostScript(directoryPath, behaviorMode) {
  const scriptPath = path.join(directoryPath, `fake_host_${behaviorMode}.mjs`);
  const summaryJson = JSON.stringify(createEngineStateSummaryFixture());
  const scriptSource = [
    `const expectedAbi = ${JSON.stringify(PROTOCOL_ABI_VERSION)};`,
    `const mode = ${JSON.stringify(behaviorMode)};`,
    `const summary = ${summaryJson};`,
    `let buffer = "";`,
    `let requestCount = 0;`,
    `process.stdin.setEncoding("utf8");`,
    `process.stdin.on("data", (chunk) => {`,
    `  buffer += chunk;`,
    `  while (buffer.includes("\\n")) {`,
    `    const newlineIndex = buffer.indexOf("\\n");`,
    `    const line = buffer.slice(0, newlineIndex);`,
    `    buffer = buffer.slice(newlineIndex + 1);`,
    `    if (!line.trim()) continue;`,
    `    requestCount += 1;`,
    `    const parsed = JSON.parse(line);`,
    `    if (parsed.op === "shutdown") {`,
    `      process.stdout.write(JSON.stringify({ kind: "shutdown_ack" }) + "\\n", () => process.exit(0));`,
    `      return;`,
    `    }`,
    `    if (requestCount === 1) {`,
    `      if (mode === "startup_hang") return;`,
    `      const abi = mode === "wrong_abi" ? "0".repeat(64) : expectedAbi;`,
    `      process.stdout.write(JSON.stringify({ kind: "abi_version", abi_version: abi }) + "\\n");`,
    `      continue;`,
    `    }`,
    `    if (mode === "verify_env_isolation") {`,
    `      if (process.env.LEAK_CANARY !== undefined) {`,
    `        process.stderr.write("ENV_LEAKED\\n", () => process.exit(2));`,
    `        return;`,
    `      }`,
    `      process.stdout.write(JSON.stringify({ kind: "state_summary", summary }) + "\\n");`,
    `      continue;`,
    `    }`,
    `    if (mode === "crash_on_second") {`,
    `      process.stderr.write("STDERR_CRASH_TAIL_DIAGNOSTIC\\n", () => process.exit(1));`,
    `      return;`,
    `    }`,
    `    if (mode === "hang_on_second") {`,
    `      return;`,
    `    }`,
    `    if (mode === "malformed_json") {`,
    `      process.stdout.write("{broken-json\\n");`,
    `      continue;`,
    `    }`,
    `    if (mode === "unsolicited_after_summary") {`,
    `      process.stdout.write(JSON.stringify({ kind: "state_summary", summary }) + "\\n");`,
    `      setTimeout(() => process.stdout.write(JSON.stringify({ kind: "shutdown_ack" }) + "\\n"), 20);`,
    `      continue;`,
    `    }`,
    `    if (mode === "oversized_stdout_line") {`,
    `      const chunkText = "x".repeat(1_048_576);`,
    `      for (let i = 0; i < 33; i += 1) process.stdout.write(chunkText);`,
    `      process.stdout.write("\\n");`,
    `      continue;`,
    `    }`,
    `    process.stdout.write(JSON.stringify({ kind: "state_summary", summary }) + "\\n");`,
    `  }`,
    `});`,
    `process.stdin.on("end", () => process.exit(0));`,
    `setTimeout(() => process.exit(0), 10000).unref();`
  ].join("\n");
  fs.writeFileSync(scriptPath, scriptSource, "utf8");
  return scriptPath;
}

/** Polls a predicate until truthy or `timeoutMs` elapses. */
async function waitUntil(predicate, timeoutMs = 2_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (predicate()) {
      return true;
    }
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  return predicate();
}

/** G-5 & INV-7: binary discovery, engineArgs validation, and spawn env isolation. */
describe("resolveStdioHostBinary, engineArgs validation, and env isolation (G-5, INV-7)", () => {
  /** Verifies binary resolution precedence (explicit > OPEN_HEX_ENGINE_BIN > release > debug) and missing-path failure. */
  test("resolves binary with explicit > OPEN_HEX_ENGINE_BIN > release > debug precedence and fails closed when absent", () => {
    const temporary = createTemporaryDirectory("stdio-resolve");
    try {
      const executableName = process.platform === "win32" ? "open-hex-stdio-host.exe" : "open-hex-stdio-host";
      const explicitPath = path.join(temporary.directoryPath, "explicit.bin");
      const environmentPath = path.join(temporary.directoryPath, "env.bin");
      const releasePath = path.join(temporary.directoryPath, "target", "release", executableName);
      const debugPath = path.join(temporary.directoryPath, "target", "debug", executableName);
      fs.mkdirSync(path.dirname(releasePath), { recursive: true });
      fs.mkdirSync(path.dirname(debugPath), { recursive: true });
      for (const filePath of [explicitPath, environmentPath, releasePath, debugPath]) {
        fs.writeFileSync(filePath, "bin");
      }

      assert.equal(
        resolveStdioHostBinary({ engineBin: explicitPath, env: { OPEN_HEX_ENGINE_BIN: environmentPath }, workspaceRoot: temporary.directoryPath }).value,
        explicitPath
      );
      assert.equal(
        resolveStdioHostBinary({ env: { OPEN_HEX_ENGINE_BIN: environmentPath }, workspaceRoot: temporary.directoryPath }).value,
        environmentPath
      );
      assert.equal(resolveStdioHostBinary({ env: {}, workspaceRoot: temporary.directoryPath }).value, releasePath);
      fs.rmSync(releasePath);
      assert.equal(resolveStdioHostBinary({ env: {}, workspaceRoot: temporary.directoryPath }).value, debugPath);

      const missingResult = resolveStdioHostBinary({ engineBin: path.join(temporary.directoryPath, "missing.bin") });
      assert.equal(missingResult.ok, false);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies invalid engineArgs fail closed with INVALID_CONFIGURATION and options.env is not forwarded to child_process.spawn. */
  test("rejects invalid engineArgs with INVALID_CONFIGURATION and does not forward options.env into child_process.spawn", async () => {
    const temporary = createTemporaryDirectory("stdio-args-env");
    try {
      const invalidArgsCases = [
        { label: "non-array engineArgs", engineArgs: "--flag" },
        { label: "non-string element", engineArgs: ["--ok", 42] },
        { label: "NUL byte in argument", engineArgs: ["bad\0arg"] }
      ];
      for (const argsCase of invalidArgsCases) {
        const result = await createStdioEngineTransport({
          engineBin: process.execPath,
          engineArgs: argsCase.engineArgs
        });
        assert.equal(result.ok, false, argsCase.label);
        assert.equal(result.error.code, "INVALID_CONFIGURATION", argsCase.label);
      }

      const envCheckScript = writeFakeStdioHostScript(temporary.directoryPath, "verify_env_isolation");
      const transportResult = await createStdioEngineTransport({
        engineArgs: [envCheckScript],
        env: {
          OPEN_HEX_ENGINE_BIN: process.execPath,
          LEAK_CANARY: "SECRET_SHOULD_NOT_ENTER_CHILD"
        },
        startupTimeoutMs: 3_000
      });
      assert.equal(transportResult.ok, true);
      try {
        const summary = await transportResult.value.getStateSummary();
        assert.equal(summary.ok, true);
      } finally {
        await transportResult.value.shutdown();
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** G-5 & INV-7: real open-hex-stdio-host RPC lifecycle, pre-send framing caps, and poison/shutdown semantics. */
describe("Real open-hex-stdio-host RPC lifecycle and pre-send framing caps (G-5, INV-7)", () => {
  /** Verifies full turn RPC lifecycle over directory_path and packed open_hex_archive_base64 against real open-hex-stdio-host. */
  test("executes full turn RPC lifecycle over directory_path and packed base64 against real open-hex-stdio-host", async () => {
    const temporary = createTemporaryDirectory("stdio-real-rpc");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const transportResult = await createStdioEngineTransport({ engineBin: resolveBuiltStdioHostBinary() });
      assert.equal(transportResult.ok, true);
      const transport = transportResult.value;
      try {
        assert.equal((await transport.abiVersion()).value, PROTOCOL_ABI_VERSION);
        const initDirectory = await transport.initMatch({ kind: "directory_path", path: scenarioDirectory }, DEFAULT_MATCH_SEED);
        assert.equal(initDirectory.ok, true);
        assert.equal(initDirectory.value.active_power, "uk");

        const fowResult = await transport.getFowView("allies");
        assert.equal(fowResult.ok, true);
        assert.equal(fowResult.value.spotted_ground_units.ger_arm_1, undefined);
        assert.equal((await transport.getTheaterFowSlice("uk", "uk_theater_west", "allies")).ok, true);
        assert.equal((await transport.getTurnLogs("allies")).ok, true);

        assert.equal((await transport.beginStage2()).ok, true);
        assert.equal((await transport.getStage2DeltaSummary()).ok, true);
        assert.equal((await transport.finishStage2()).ok, true);

        assert.equal((await transport.validateAction(ILLEGAL_UK_GROUND_MOVE_ACTION)).value.valid, false);
        assert.equal((await transport.validateAction(LEGAL_UK_GROUND_MOVE_ACTION)).value.valid, true);
        assert.equal((await transport.applyAction(LEGAL_UK_GROUND_MOVE_ACTION)).ok, true);
        assert.equal(
          (
            await transport.executeTheaterPlan({
              match_seed: DEFAULT_MATCH_SEED,
              major_power_id: "uk",
              role_id: "theater_west",
              theater_command_id: "uk_theater_west",
              plan: null,
              fallback_mode: "hold",
              prior_plan: null
            })
          ).ok,
          true
        );

        const endTurnResult = await transport.endTurn();
        assert.equal(endTurnResult.ok, true);
        assert.equal(endTurnResult.value.next_active_power, "germany");

        const packed = await packScenarioDirToOpenHexBytes(scenarioDirectory);
        assert.equal(packed.ok, true);
        const initBase64 = await transport.initMatch(
          { kind: "open_hex_archive_base64", openhex_base64: Buffer.from(packed.value).toString("base64") },
          DEFAULT_MATCH_SEED
        );
        assert.equal(initBase64.ok, true);
      } finally {
        assert.equal((await transport.shutdown()).ok, true);
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies outbound 23 MiB archive and 32 MiB frame caps fail pre-send without poisoning, and poison()/shutdown() work cleanly. */
  test("rejects oversized outbound base64/frames without poisoning and enforces poison() with idempotent shutdown()", async () => {
    const transportResult = await createStdioEngineTransport({ engineBin: resolveBuiltStdioHostBinary() });
    assert.equal(transportResult.ok, true);
    const transport = transportResult.value;
    try {
      const oversizedBase64 = "A".repeat(Math.ceil(((MAX_OPENHEX_BASE64_DECODED_BYTES + 3) * 4) / 3));
      const archiveCheck = await transport.initMatch(
        { kind: "open_hex_archive_base64", openhex_base64: oversizedBase64 },
        DEFAULT_MATCH_SEED
      );
      assert.equal(archiveCheck.ok, false);
      assert.equal(archiveCheck.error.code, "SCENARIO_ARCHIVE_ERROR");
      assert.equal(transport.isPoisoned, false);

      const oversizedPath = "a".repeat(MAX_STDIO_LINE_BYTES + 64);
      const lineCapCheck = await transport.initMatch({ kind: "directory_path", path: oversizedPath }, DEFAULT_MATCH_SEED);
      assert.equal(lineCapCheck.ok, false);
      assert.equal(lineCapCheck.error.code, "ENGINE_TRANSPORT_ERROR");
      assert.equal(transport.isPoisoned, false);

      transport.poison({ code: "ABORTED", message: "Caller poisoned transport.", retryable: false });
      assert.equal(transport.isPoisoned, true);
      const postPoison = await transport.getStateSummary();
      assert.equal(postPoison.ok, false);
      assert.equal(postPoison.error.code, "ABORTED");
    } finally {
      assert.equal((await transport.shutdown()).ok, true);
      assert.equal((await transport.shutdown()).ok, true);
    }
  });
});

/** G-5 & INV-7: faulty stdio child handling, poisoning, and process listener cleanup. */
describe("StdioEngineTransport fault handling and listener lifecycle (G-5, INV-7)", () => {
  /** Verifies startup ABI mismatch and startup timeout fail closed and clean up process exit listeners. */
  test("fails closed on startup ABI_VERSION_MISMATCH and startup timeout without leaking process listeners", async () => {
    const temporary = createTemporaryDirectory("stdio-startup-faults");
    try {
      const startupCases = [
        { mode: "wrong_abi", timeoutMs: 3_000, expectedCode: "ABI_VERSION_MISMATCH" },
        { mode: "startup_hang", timeoutMs: 150, expectedCode: "ENGINE_TIMEOUT" }
      ];
      for (const startupCase of startupCases) {
        const beforeExitCount = process.listenerCount("exit");
        const scriptPath = writeFakeStdioHostScript(temporary.directoryPath, startupCase.mode);
        const result = await createStdioEngineTransport({
          engineBin: process.execPath,
          engineArgs: [scriptPath],
          startupTimeoutMs: startupCase.timeoutMs
        });
        assert.equal(result.ok, false, startupCase.mode);
        assert.equal(result.error.code, startupCase.expectedCode, startupCase.mode);
        assert.equal(process.listenerCount("exit"), beforeExitCount, startupCase.mode);
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies runtime crash (with stderr tail), timeout, malformed JSON, and oversized stdout line poison transport and reject waiters. */
  test("poisons transport and rejects queued waiters on crash with stderr tail, timeout, malformed JSON, and oversized stdout line", async () => {
    const temporary = createTemporaryDirectory("stdio-runtime-faults");
    try {
      const runtimeFaultCases = [
        { mode: "crash_on_second", requestTimeoutMs: 3_000, expectedCode: "ENGINE_PROCESS_CRASHED", expectedMessageSubstring: "STDERR_CRASH_TAIL_DIAGNOSTIC" },
        { mode: "hang_on_second", requestTimeoutMs: 150, expectedCode: "ENGINE_TIMEOUT" },
        { mode: "malformed_json", requestTimeoutMs: 3_000, expectedCode: "ENGINE_TRANSPORT_ERROR" },
        { mode: "oversized_stdout_line", requestTimeoutMs: 5_000, expectedCode: "ENGINE_TRANSPORT_ERROR" }
      ];
      for (const faultCase of runtimeFaultCases) {
        const scriptPath = writeFakeStdioHostScript(temporary.directoryPath, faultCase.mode);
        const transportResult = await createStdioEngineTransport({
          engineBin: process.execPath,
          engineArgs: [scriptPath],
          startupTimeoutMs: 3_000,
          requestTimeoutMs: faultCase.requestTimeoutMs
        });
        assert.equal(transportResult.ok, true, faultCase.mode);
        try {
          const [firstCall, queuedWaiter] = await Promise.all([
            transportResult.value.getStateSummary(),
            transportResult.value.getStateSummary()
          ]);
          assert.equal(firstCall.ok, false, faultCase.mode);
          assert.equal(firstCall.error.code, faultCase.expectedCode, faultCase.mode);
          if (faultCase.expectedMessageSubstring) {
            assert.equal(firstCall.error.message.includes(faultCase.expectedMessageSubstring), true, faultCase.mode);
          }
          assert.equal(queuedWaiter.ok, false, faultCase.mode);
          assert.equal(transportResult.value.isPoisoned, true, faultCase.mode);
        } finally {
          await transportResult.value.shutdown();
        }
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies unsolicited stdout after a completed RPC deterministically poisons the idle transport. */
  test("poisons transport when unsolicited stdout arrives while idle after a completed RPC", async () => {
    const temporary = createTemporaryDirectory("stdio-unsolicited");
    try {
      const scriptPath = writeFakeStdioHostScript(temporary.directoryPath, "unsolicited_after_summary");
      const transportResult = await createStdioEngineTransport({
        engineBin: process.execPath,
        engineArgs: [scriptPath],
        startupTimeoutMs: 3_000
      });
      assert.equal(transportResult.ok, true);
      try {
        const summary = await transportResult.value.getStateSummary();
        assert.equal(summary.ok, true);
        const becamePoisoned = await waitUntil(() => transportResult.value.isPoisoned, 2_000);
        assert.equal(becamePoisoned, true);
      } finally {
        await transportResult.value.shutdown();
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies installSignalHandlers defaults to false and installs/cleans up SIGINT/SIGTERM listeners strictly when opted in. */
  test("respects opt-in installSignalHandlers and removes process listeners cleanly on shutdown", async () => {
    const beforeExit = process.listenerCount("exit");
    const beforeSigint = process.listenerCount("SIGINT");
    const beforeSigterm = process.listenerCount("SIGTERM");

    const defaultTransport = await createStdioEngineTransport({ engineBin: resolveBuiltStdioHostBinary() });
    assert.equal(defaultTransport.ok, true);
    try {
      assert.equal(process.listenerCount("SIGINT"), beforeSigint);
      assert.equal(process.listenerCount("SIGTERM"), beforeSigterm);
    } finally {
      await defaultTransport.value.shutdown();
    }
    assert.equal(process.listenerCount("exit"), beforeExit);

    const optInTransport = await createStdioEngineTransport({
      engineBin: resolveBuiltStdioHostBinary(),
      installSignalHandlers: true
    });
    assert.equal(optInTransport.ok, true);
    try {
      assert.equal(process.listenerCount("SIGINT"), beforeSigint + 1);
      assert.equal(process.listenerCount("SIGTERM"), beforeSigterm + 1);
    } finally {
      await optInTransport.value.shutdown();
    }
    assert.equal(process.listenerCount("exit"), beforeExit);
    assert.equal(process.listenerCount("SIGINT"), beforeSigint);
    assert.equal(process.listenerCount("SIGTERM"), beforeSigterm);
  });
});
