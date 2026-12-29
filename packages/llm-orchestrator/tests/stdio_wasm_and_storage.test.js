/**
 * Offline unit and real-subprocess integration tests for `resolveStdioHostBinary`,
 * `createStdioEngineTransport`, browser-safe `createWasmEngineTransport`, and
 * atomic `createNodeFsStorageAdapter` (`design.md` §2.3.4; covers `G-5`, `INV-5`, `INV-7`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { pathToFileURL } from "node:url";
import { PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";
import {
  MAX_OPENHEX_BASE64_DECODED_BYTES,
  createWasmEngineTransport
} from "../dist/browser/index.js";
import {
  createNodeFsStorageAdapter,
  createStdioEngineTransport,
  packScenarioDirToOpenHexBytes,
  resolveStdioHostBinary
} from "../dist/node/index.js";
import {
  DEFAULT_MATCH_SEED,
  ILLEGAL_UK_GROUND_MOVE_ACTION,
  LEGAL_UK_GROUND_MOVE_ACTION,
  createEngineStateSummaryFixture,
  createMockWasmBridgeModule,
  createTemporaryDirectory,
  resolveBuiltStdioHostBinary,
  tryCreateDirectoryLink,
  writeMinimalLandScenarioDirectory
} from "./fixtures.js";

/** Writes a minimal ESM script loaded via `NODE_OPTIONS=--import=...` to emulate faulty stdio host behaviors. */
function writeFakeStdioHostModule(directoryPath, behaviorMode) {
  const scriptPath = path.join(directoryPath, `fake_host_${behaviorMode}.mjs`);
  const scriptSource = [
    `const expectedAbi = ${JSON.stringify(PROTOCOL_ABI_VERSION)};`,
    `const mode = ${JSON.stringify(behaviorMode)};`,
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
    `    if (requestCount === 1) {`,
    `      const abi = mode === "wrong_abi" ? "0".repeat(64) : expectedAbi;`,
    `      process.stdout.write(JSON.stringify({ kind: "abi_version", abi_version: abi }) + "\\n");`,
    `      if (mode === "unsolicited_stdout") {`,
    `        setTimeout(() => process.stdout.write(JSON.stringify({ kind: "shutdown_ack" }) + "\\n"), 30);`,
    `      }`,
    `      continue;`,
    `    }`,
    `    if (mode === "crash_on_second") {`,
    `      process.stderr.write("STDERR_CRASH_TAIL_DIAGNOSTIC\\n");`,
    `      process.exit(1);`,
    `    }`,
    `    if (mode === "malformed_json") {`,
    `      process.stdout.write("{broken-json\\n");`,
    `    }`,
    `  }`,
    `});`,
    `process.stdin.on("end", () => process.exit(0));`,
    `setTimeout(() => process.exit(0), 5000).unref();`
  ].join("\n");
  fs.writeFileSync(scriptPath, scriptSource, "utf8");
  return scriptPath;
}

/** G-5 & INV-7: StdioEngineTransport binary resolution, real host RPCs, framing, and poisoning. */
describe("StdioEngineTransport and resolveStdioHostBinary (G-5, INV-7)", () => {
  test("resolves binary with explicit > OPEN_HEX_ENGINE_BIN > release > debug precedence and fails closed when absent", () => {
    const temporary = createTemporaryDirectory("stdio-resolve");
    try {
      const executableName =
        process.platform === "win32" ? "open-hex-stdio-host.exe" : "open-hex-stdio-host";
      const explicitPath = path.join(temporary.directoryPath, "explicit.bin");
      const environmentPath = path.join(temporary.directoryPath, "env.bin");
      const releasePath = path.join(temporary.directoryPath, "target", "release", executableName);
      const debugPath = path.join(temporary.directoryPath, "target", "debug", executableName);

      fs.mkdirSync(path.dirname(releasePath), { recursive: true });
      fs.mkdirSync(path.dirname(debugPath), { recursive: true });
      fs.writeFileSync(explicitPath, "bin");
      fs.writeFileSync(environmentPath, "bin");
      fs.writeFileSync(releasePath, "bin");
      fs.writeFileSync(debugPath, "bin");

      const explicitResult = resolveStdioHostBinary({
        engineBin: explicitPath,
        env: { OPEN_HEX_ENGINE_BIN: environmentPath },
        workspaceRoot: temporary.directoryPath
      });
      assert.equal(explicitResult.ok, true);
      assert.equal(explicitResult.value, explicitPath);

      const environmentResult = resolveStdioHostBinary({
        env: { OPEN_HEX_ENGINE_BIN: environmentPath },
        workspaceRoot: temporary.directoryPath
      });
      assert.equal(environmentResult.ok, true);
      assert.equal(environmentResult.value, environmentPath);

      const releaseResult = resolveStdioHostBinary({
        env: {},
        workspaceRoot: temporary.directoryPath
      });
      assert.equal(releaseResult.ok, true);
      assert.equal(releaseResult.value, releasePath);

      fs.rmSync(releasePath);
      const debugResult = resolveStdioHostBinary({
        env: {},
        workspaceRoot: temporary.directoryPath
      });
      assert.equal(debugResult.ok, true);
      assert.equal(debugResult.value, debugPath);

      const missingResult = resolveStdioHostBinary({
        engineBin: path.join(temporary.directoryPath, "missing.bin")
      });
      assert.equal(missingResult.ok, false);
    } finally {
      temporary.cleanup();
    }
  });

  test("executes full turn lifecycle against real open-hex-stdio-host and pre-validates outbound frame limits without poisoning", async () => {
    const temporary = createTemporaryDirectory("stdio-real");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const transportResult = await createStdioEngineTransport({
        engineBin: resolveBuiltStdioHostBinary()
      });
      assert.equal(transportResult.ok, true);
      const transport = transportResult.value;

      try {
        const abiResult = await transport.abiVersion();
        assert.equal(abiResult.ok, true);
        assert.equal(abiResult.value, PROTOCOL_ABI_VERSION);

        // Pre-send 23 MiB decoded archive check fails closed WITHOUT poisoning live child.
        const oversizedBase64 = "A".repeat(Math.ceil(((MAX_OPENHEX_BASE64_DECODED_BYTES + 3) * 4) / 3));
        const oversizedArchiveResult = await transport.initMatch(
          { kind: "open_hex_archive_base64", openhex_base64: oversizedBase64 },
          DEFAULT_MATCH_SEED
        );
        assert.equal(oversizedArchiveResult.ok, false);
        assert.equal(oversizedArchiveResult.error.code, "SCENARIO_ARCHIVE_ERROR");
        assert.equal(transport.isPoisoned, false);

        const initDirectoryResult = await transport.initMatch(
          { kind: "directory_path", path: scenarioDirectory },
          DEFAULT_MATCH_SEED
        );
        assert.equal(initDirectoryResult.ok, true);
        assert.equal(initDirectoryResult.value.active_power, "uk");

        const fowResult = await transport.getFowView("allies");
        assert.equal(fowResult.ok, true);
        assert.equal(fowResult.value.spotted_ground_units.ger_arm_1, undefined);

        const sliceResult = await transport.getTheaterFowSlice("uk", "uk_theater_west", "allies");
        assert.equal(sliceResult.ok, true);

        const logsResult = await transport.getTurnLogs("allies");
        assert.equal(logsResult.ok, true);

        assert.equal((await transport.beginStage2()).ok, true);
        const deltaResult = await transport.getStage2DeltaSummary();
        assert.equal(deltaResult.ok, true);
        assert.equal((await transport.finishStage2()).ok, true);

        const illegalValidation = await transport.validateAction(ILLEGAL_UK_GROUND_MOVE_ACTION);
        assert.equal(illegalValidation.ok, true);
        assert.equal(illegalValidation.value.valid, false);

        const legalValidation = await transport.validateAction(LEGAL_UK_GROUND_MOVE_ACTION);
        assert.equal(legalValidation.ok, true);
        assert.equal(legalValidation.value.valid, true);

        const applyResult = await transport.applyAction(LEGAL_UK_GROUND_MOVE_ACTION);
        assert.equal(applyResult.ok, true);

        const theaterExecutionResult = await transport.executeTheaterPlan({
          match_seed: DEFAULT_MATCH_SEED,
          major_power_id: "uk",
          role_id: "theater_west",
          theater_command_id: "uk_theater_west",
          plan: null,
          fallback_mode: "hold",
          prior_plan: null
        });
        assert.equal(theaterExecutionResult.ok, true);

        const endTurnResult = await transport.endTurn();
        assert.equal(endTurnResult.ok, true);
        assert.equal(endTurnResult.value.next_active_power, "germany");

        // Verify packed base64 initMatch also succeeds on the same live host.
        const packedBytes = await packScenarioDirToOpenHexBytes(scenarioDirectory);
        assert.equal(packedBytes.ok, true);
        const initArchiveResult = await transport.initMatch(
          {
            kind: "open_hex_archive_base64",
            openhex_base64: Buffer.from(packedBytes.value).toString("base64")
          },
          DEFAULT_MATCH_SEED
        );
        assert.equal(initArchiveResult.ok, true);

        // Verify explicit poison(reason) blocks subsequent RPCs while shutdown stays idempotent.
        const poisonError = {
          code: "ABORTED",
          message: "Caller poisoned transport.",
          retryable: false
        };
        transport.poison(poisonError);
        assert.equal(transport.isPoisoned, true);
        const postPoisonResult = await transport.getStateSummary();
        assert.equal(postPoisonResult.ok, false);
        assert.equal(postPoisonResult.error.code, "ABORTED");
      } finally {
        assert.equal((await transport.shutdown()).ok, true);
        assert.equal((await transport.shutdown()).ok, true);
      }
    } finally {
      temporary.cleanup();
    }
  });

  test("handles ABI_VERSION_MISMATCH, crash stderr tail, request timeout, and unsolicited idle stdout poisoning", async () => {
    const temporary = createTemporaryDirectory("stdio-faults");
    try {
      const wrongAbiScript = writeFakeStdioHostModule(temporary.directoryPath, "wrong_abi");
      const wrongAbiResult = await createStdioEngineTransport({
        engineBin: process.execPath,
        env: { ...process.env, NODE_OPTIONS: `--import=${pathToFileURL(wrongAbiScript).href}` },
        startupTimeoutMs: 3_000
      });
      assert.equal(wrongAbiResult.ok, false);
      assert.equal(wrongAbiResult.error.code, "ABI_VERSION_MISMATCH");

      const crashScript = writeFakeStdioHostModule(temporary.directoryPath, "crash_on_second");
      const crashTransportResult = await createStdioEngineTransport({
        engineBin: process.execPath,
        env: { ...process.env, NODE_OPTIONS: `--import=${pathToFileURL(crashScript).href}` },
        startupTimeoutMs: 3_000,
        requestTimeoutMs: 3_000
      });
      assert.equal(crashTransportResult.ok, true);
      try {
        const [firstCrashCall, queuedWaiterCall] = await Promise.all([
          crashTransportResult.value.getStateSummary(),
          crashTransportResult.value.getStateSummary()
        ]);
        assert.equal(firstCrashCall.ok, false);
        assert.equal(firstCrashCall.error.code, "ENGINE_PROCESS_CRASHED");
        assert.equal(queuedWaiterCall.ok, false);
        assert.equal(crashTransportResult.value.isPoisoned, true);
      } finally {
        await crashTransportResult.value.shutdown();
      }

      const hangScript = writeFakeStdioHostModule(temporary.directoryPath, "hang_on_second");
      const timeoutTransportResult = await createStdioEngineTransport({
        engineBin: process.execPath,
        env: { ...process.env, NODE_OPTIONS: `--import=${pathToFileURL(hangScript).href}` },
        startupTimeoutMs: 3_000,
        requestTimeoutMs: 150
      });
      assert.equal(timeoutTransportResult.ok, true);
      try {
        const timedOutResult = await timeoutTransportResult.value.getStateSummary();
        assert.equal(timedOutResult.ok, false);
        assert.equal(timedOutResult.error.code, "ENGINE_TIMEOUT");
        assert.equal(timeoutTransportResult.value.isPoisoned, true);
      } finally {
        await timeoutTransportResult.value.shutdown();
      }

      const idleStdoutScript = writeFakeStdioHostModule(temporary.directoryPath, "unsolicited_stdout");
      const idleTransportResult = await createStdioEngineTransport({
        engineBin: process.execPath,
        env: { ...process.env, NODE_OPTIONS: `--import=${pathToFileURL(idleStdoutScript).href}` },
        startupTimeoutMs: 3_000
      });
      assert.equal(idleTransportResult.ok, true);
      try {
        await new Promise((resolve) => setTimeout(resolve, 120));
        assert.equal(idleTransportResult.value.isPoisoned, true);
      } finally {
        await idleTransportResult.value.shutdown();
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** G-5, INV-5 & INV-7: browser-safe WasmEngineTransport serialized queue and trap recovery. */
describe("createWasmEngineTransport serialized queue and WebAssembly.RuntimeError recovery (G-5, INV-5, INV-7)", () => {
  test("fails closed when optional wasm-bridge is unavailable or directory_path lacks packScenarioDir", async () => {
    const missingBridgeResult = await createWasmEngineTransport({});
    assert.equal(missingBridgeResult.ok, false);
    assert.equal(missingBridgeResult.error.code, "ENGINE_TRANSPORT_ERROR");

    const { wasmModule, createdInstances } = createMockWasmBridgeModule();
    const transportResult = await createWasmEngineTransport({ wasmModule });
    assert.equal(transportResult.ok, true);
    try {
      const noPackerResult = await transportResult.value.initMatch(
        { kind: "directory_path", path: "/virtual/scenario" },
        DEFAULT_MATCH_SEED
      );
      assert.equal(noPackerResult.ok, false);
      assert.equal(noPackerResult.error.code, "SCENARIO_ARCHIVE_ERROR");
    } finally {
      await transportResult.value.shutdown();
    }
    assert.equal(createdInstances[0].freeCount, 1);
  });

  test("recovers from WebAssembly.RuntimeError without freeing trapped instance, uses direct restore handle, and frees untrapped fresh instance on failure", async () => {
    const shouldTrapFirstInstance = true;
    let capturedRestoreHandle = null;
    const { wasmModule, initCalls, createdInstances } = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && shouldTrapFirstInstance && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("unreachable trap");
        }
        if (request.op === "init_match" || request.op === "get_state_summary") {
          return JSON.stringify({ kind: "state_summary", summary: createEngineStateSummaryFixture() });
        }
        if (request.op === "abi_version") {
          return JSON.stringify({ kind: "abi_version", abi_version: PROTOCOL_ABI_VERSION });
        }
        return JSON.stringify({ kind: "shutdown_ack" });
      }
    });

    const recoveredTransportResult = await createWasmEngineTransport({
      wasmModule,
      async restoreSession(freshTransport) {
        capturedRestoreHandle = freshTransport;
        const shutdownAttempt = await freshTransport.shutdown();
        assert.equal(shutdownAttempt.ok, false);
        return await freshTransport.initMatch(
          { kind: "open_hex_archive_base64", openhex_base64: "UEsDBA==" },
          DEFAULT_MATCH_SEED
        );
      }
    });
    assert.equal(recoveredTransportResult.ok, true);
    const transport = recoveredTransportResult.value;

    try {
      const [trappedResult, queuedResult] = await Promise.all([
        transport.getStateSummary(),
        transport.getStateSummary()
      ]);
      assert.equal(trappedResult.ok, false);
      assert.equal(trappedResult.error.code, "WASM_RUNTIME_RECOVERED");
      assert.equal(queuedResult.ok, false);
      assert.equal(queuedResult.error.code, "WASM_RUNTIME_RECOVERED");
      assert.equal(initCalls.length, 2);
      assert.equal(initCalls[1].forceFreshInstance, true);
      assert.equal(createdInstances[0].freeCount, 0);

      // Recovery-scoped direct handle invalidates itself once restoreSession settles.
      const staleHandleResult = await capturedRestoreHandle.getStateSummary();
      assert.equal(staleHandleResult.ok, false);

      // Subsequent call succeeds on the recovered fresh instance.
      const postRecoverySummary = await transport.getStateSummary();
      assert.equal(postRecoverySummary.ok, true);
    } finally {
      await transport.shutdown();
    }
    assert.equal(createdInstances[1].freeCount, 1);

    // Failed restoreSession frees untrapped fresh instance and permanently poisons transport.
    const failingMock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        if (request.op === "abi_version") {
          return JSON.stringify({ kind: "abi_version", abi_version: PROTOCOL_ABI_VERSION });
        }
        return JSON.stringify({ kind: "state_summary", summary: createEngineStateSummaryFixture() });
      }
    });
    const failedRecoveryTransport = await createWasmEngineTransport({
      wasmModule: failingMock.wasmModule,
      async restoreSession() {
        return {
          ok: false,
          error: { code: "STORAGE_IO_ERROR", message: "No checkpoint", retryable: false }
        };
      }
    });
    assert.equal(failedRecoveryTransport.ok, true);
    const failedOutcome = await failedRecoveryTransport.value.getStateSummary();
    assert.equal(failedOutcome.ok, false);
    assert.equal(failedOutcome.error.code, "WASM_RUNTIME_RECOVERY_FAILED");
    assert.equal(failedRecoveryTransport.value.isPoisoned, true);
    assert.equal(failingMock.createdInstances[0].freeCount, 0);
    assert.equal(failingMock.createdInstances[1].freeCount, 1);
  });
});

/** G-5 & INV-7: atomic NodeFsStorageAdapter writes, key hardening, and temp-suffix exclusion. */
describe("createNodeFsStorageAdapter atomic writes and path hardening (G-5, INV-7)", () => {
  test("performs atomic write/read/list/delete round-trips, preserves caller .tmp keys, and hides .__openhex_tmp files", async () => {
    const temporary = createTemporaryDirectory("storage-ok");
    try {
      const adapterResult = createNodeFsStorageAdapter(temporary.directoryPath);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;

      const missingRead = await storage.readBytes("sessions/missing.json");
      assert.equal(missingRead.ok, true);
      assert.equal(missingRead.value, null);

      const initialPayload = new TextEncoder().encode("{\"turn\":1}");
      const updatedPayload = new TextEncoder().encode("{\"turn\":2}");
      assert.equal((await storage.writeBytesAtomic("sessions/match_1.json", initialPayload)).ok, true);
      assert.equal((await storage.writeBytesAtomic("sessions/match_1.json", updatedPayload)).ok, true);
      assert.equal((await storage.writeBytesAtomic("sessions/notes.tmp", initialPayload)).ok, true);

      // Drop a simulated stray internal staging file to verify listKeys hides it.
      fs.writeFileSync(
        path.join(temporary.directoryPath, "sessions", "orphan.123.abc.__openhex_tmp"),
        "staging"
      );

      const readBack = await storage.readBytes("sessions/match_1.json");
      assert.equal(readBack.ok, true);
      assert.deepEqual(Buffer.from(readBack.value), Buffer.from(updatedPayload));

      const listedKeys = await storage.listKeys("sessions/");
      assert.equal(listedKeys.ok, true);
      assert.equal(listedKeys.value.includes("sessions/match_1.json"), true);
      assert.equal(listedKeys.value.includes("sessions/notes.tmp"), true);
      assert.equal(
        listedKeys.value.some((key) => key.endsWith(".__openhex_tmp")),
        false
      );

      assert.equal((await storage.deleteKey("sessions/match_1.json")).ok, true);
      assert.equal((await storage.deleteKey("sessions/match_1.json")).ok, true);
    } finally {
      temporary.cleanup();
    }
  });

  test("rejects traversal, drive prefixes, Windows reserved stems before dots, trailing dots/spaces, staging suffix, and escaping symlinks", async () => {
    const temporary = createTemporaryDirectory("storage-hardening");
    try {
      const storageRoot = path.join(temporary.directoryPath, "root");
      const outsideDirectory = path.join(temporary.directoryPath, "outside");
      fs.mkdirSync(storageRoot, { recursive: true });
      fs.mkdirSync(outsideDirectory, { recursive: true });
      const createdSymlink = tryCreateDirectoryLink(
        outsideDirectory,
        path.join(storageRoot, "escape_dir")
      );

      const adapterResult = createNodeFsStorageAdapter(storageRoot);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;
      const sampleBytes = new TextEncoder().encode("test");

      const rejectedKeys = [
        "../escape.json",
        "nested/../escape.json",
        "/leading/slash.json",
        "back\\slash.json",
        "C:drive.json",
        "nul\0byte.json",
        "con.json",
        "NUL.save",
        "PRN",
        "AUX",
        "COM1.txt",
        "LPT9",
        "trailing_dot.",
        "trailing_space ",
        "forged.__openhex_tmp",
        ...(createdSymlink ? ["escape_dir/outside.json"] : [])
      ];

      for (const rejectedKey of rejectedKeys) {
        const writeResult = await storage.writeBytesAtomic(rejectedKey, sampleBytes);
        assert.equal(writeResult.ok, false, `writeBytesAtomic should reject ${JSON.stringify(rejectedKey)}`);
        assert.equal(writeResult.error.code, "STORAGE_IO_ERROR", rejectedKey);
      }
    } finally {
      temporary.cleanup();
    }
  });
});
