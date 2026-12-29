/**
 * Node `StdioEngineTransport` spawning and communicating with `open-hex-stdio-host`
 * over newline-delimited JSON stdio with raw-byte frame caps, spawn env isolation
 * (`REV-034`), fail-closed poisoning, bounded `stderr` diagnostics, and opt-in
 * signal cleanup (`design.md` §2.3.4; covers `G-5`, `INV-7`).
 */

import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import type {
  EngineTransportRequest,
  EngineTransportResponse
} from "@open-hex/protocol-types";
import {
  DEFAULT_STDIO_REQUEST_TIMEOUT_MS,
  DEFAULT_STDIO_STARTUP_TIMEOUT_MS,
  type EngineTransport,
  MAX_OPENHEX_BASE64_DECODED_BYTES,
  MAX_STDIO_LINE_BYTES,
  type OrchestratorError,
  type OrchestratorResult,
  PROTOCOL_ABI_VERSION,
  type StdioTransportOptions,
  scrubSecrets
} from "@open-hex/llm-orchestrator";
import { MAX_INT32_TIMEOUT_MS } from "../../dist/browser/constants.js";
import {
  buildEngineTransportRpcMethods,
  validateWireResponseEnvelope
} from "../../dist/browser/engine_wire.js";
import {
  createOrchestratorError,
  errorResult,
  formatUntrustedPrimitiveSafely,
  isSafeIntegerInRange,
  okResult,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";
import { resolveWorkspaceRoot } from "./workspace_paths.js";

/** Maximum retained `stderr` diagnostic tail bytes attached to crash errors (4 KiB). */
const MAX_STDERR_TAIL_BYTES = 4_096;

/** Grace window in milliseconds waiting for `{ op: "shutdown" }` before `SIGKILL`. */
const SHUTDOWN_GRACE_MS = 500;

/** Strict fatal UTF-8 decoder rejecting invalid byte sequences from child `stdout`. */
const STRICT_UTF8_DECODER = new TextDecoder("utf-8", { fatal: true });

/** Pending serialized stdio RPC waiting on a single newline-delimited JSON response. */
interface QueuedStdioRequest {
  readonly linePayload: string;
  readonly timeoutMs: number;
  readonly resolve: (result: OrchestratorResult<EngineTransportResponse>) => void;
}

/** Mutable runtime state shared across stdio transport framing, queue, and shutdown helpers. */
interface StdioTransportState {
  readonly child: ChildProcessWithoutNullStreams;
  readonly requestTimeoutMs: number;
  readonly unregisterProcessListeners: () => void;
  poisonedReason: OrchestratorError | null;
  shuttingDown: boolean;
  shutdownPromise: Promise<OrchestratorResult<void>> | null;
  childExited: boolean;
  stderrTail: Buffer;
  stdoutChunks: Buffer[];
  stdoutBufferedBytes: number;
  inFlight: {
    readonly request: QueuedStdioRequest;
    readonly timerHandle: ReturnType<typeof setTimeout>;
  } | null;
  readonly pendingQueue: QueuedStdioRequest[];
  cleanupActiveDrainListeners: (() => void) | null;
}

/** Reports whether `candidatePath` exists and resolves to a regular file. */
function isExistingRegularFile(candidatePath: string): boolean {
  try {
    return fs.statSync(candidatePath).isFile();
  } catch {
    return false;
  }
}

/**
 * Resolves the `open-hex-stdio-host` binary path using strict precedence:
 * (1) explicit `engineBin`, (2) `OPEN_HEX_ENGINE_BIN`, (3) workspace `target/release`,
 * (4) workspace `target/debug` (`design.md` §2.3.4).
 *
 * @param options - Optional explicit binary path, environment map, and workspace root override.
 * @returns Resolved binary path on success, or `ENGINE_TRANSPORT_ERROR` if absent.
 */
export function resolveStdioHostBinary(options?: {
  readonly engineBin?: string;
  readonly env?: Readonly<Record<string, string | undefined>>;
  readonly workspaceRoot?: string;
}): OrchestratorResult<string> {
  const environment = options?.env ?? process.env;
  if (options?.engineBin !== undefined && options.engineBin.trim().length > 0) {
    const explicitPath = options.engineBin.trim();
    if (isExistingRegularFile(explicitPath)) {
      return okResult(explicitPath);
    }
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      `Explicit open-hex-stdio-host binary not found at "${explicitPath}".`,
      false
    );
  }

  const environmentBinary = environment.OPEN_HEX_ENGINE_BIN;
  if (typeof environmentBinary === "string" && environmentBinary.trim().length > 0) {
    const trimmedEnvironmentPath = environmentBinary.trim();
    if (isExistingRegularFile(trimmedEnvironmentPath)) {
      return okResult(trimmedEnvironmentPath);
    }
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      `OPEN_HEX_ENGINE_BIN target not found at "${trimmedEnvironmentPath}".`,
      false
    );
  }

  const workspaceRoot = options?.workspaceRoot ?? resolveWorkspaceRoot();
  const binaryFilename =
    process.platform === "win32" ? "open-hex-stdio-host.exe" : "open-hex-stdio-host";
  const releaseCandidate = path.join(workspaceRoot, "target", "release", binaryFilename);
  if (isExistingRegularFile(releaseCandidate)) {
    return okResult(releaseCandidate);
  }
  const debugCandidate = path.join(workspaceRoot, "target", "debug", binaryFilename);
  if (isExistingRegularFile(debugCandidate)) {
    return okResult(debugCandidate);
  }

  return errorResult(
    "ENGINE_TRANSPORT_ERROR",
    "Unable to locate open-hex-stdio-host binary; supply --engine-bin, set OPEN_HEX_ENGINE_BIN, or run cargo build.",
    false
  );
}

/** Validates optional `StdioTransportOptions.engineArgs` fail-closed with `INVALID_CONFIGURATION`. */
function validateEngineArgs(rawArgs: unknown): OrchestratorResult<readonly string[]> {
  if (rawArgs === undefined) {
    return okResult([]);
  }
  if (!Array.isArray(rawArgs)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "StdioTransportOptions.engineArgs must be an array of strings.",
      false
    );
  }
  for (const argument of rawArgs) {
    if (typeof argument !== "string" || argument.includes("\0")) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "StdioTransportOptions.engineArgs elements must be strings free of NUL bytes.",
        false
      );
    }
  }
  return okResult(rawArgs as readonly string[]);
}

/** Computes decoded byte count of a standard base64 payload without allocating the full decoded buffer. */
function computeBase64DecodedByteLength(base64Text: string): number {
  const trimmed = base64Text.trim();
  if (trimmed.length === 0) {
    return 0;
  }
  let padding = 0;
  if (trimmed.endsWith("==")) {
    padding = 2;
  } else if (trimmed.endsWith("=")) {
    padding = 1;
  }
  return Math.max(0, Math.floor((trimmed.length * 3) / 4) - padding);
}

/** Terminates a child process safely ignoring already-exited errors. */
function forceKillChild(child: ChildProcessWithoutNullStreams): void {
  try {
    if (child.exitCode === null && child.signalCode === null) {
      child.kill("SIGKILL");
    }
  } catch {
    try {
      child.kill();
    } catch {
      // Child already exited.
    }
  }
}

/** Formats scrubbed bounded `stderr` tail diagnostics for crash messages. */
function formatStderrDiagnostic(state: StdioTransportState): string {
  if (state.stderrTail.length === 0) {
    return "";
  }
  const rawTail = state.stderrTail.toString("utf8").trim();
  if (rawTail.length === 0) {
    return "";
  }
  return ` (stderr: ${scrubSecrets(rawTail, {})})`;
}

/** Detaches active backpressure drain listeners and rejects all in-flight and queued requests. */
function rejectAllPendingRequests(
  state: StdioTransportState,
  error: OrchestratorError
): void {
  if (state.cleanupActiveDrainListeners !== null) {
    const cleanup = state.cleanupActiveDrainListeners;
    state.cleanupActiveDrainListeners = null;
    cleanup();
  }
  if (state.inFlight !== null) {
    const current = state.inFlight;
    state.inFlight = null;
    clearTimeout(current.timerHandle);
    current.request.resolve({ ok: false, error });
  }
  const drained = state.pendingQueue.splice(0, state.pendingQueue.length);
  for (const waiter of drained) {
    waiter.resolve({ ok: false, error });
  }
}

/** Permanently poisons transport, detaches process listeners, kills child subprocess, and rejects queued callers. */
function poisonAndKillTransport(state: StdioTransportState, reason: OrchestratorError): void {
  if (state.poisonedReason === null) {
    state.poisonedReason = reason;
  }
  state.unregisterProcessListeners();
  forceKillChild(state.child);
  rejectAllPendingRequests(state, state.poisonedReason);
}

/** Registers guarded backpressure drain listeners on `child.stdin` for a non-flushed write. */
function attachStdinDrainListeners(state: StdioTransportState): void {
  const cleanupDrainListeners = (): void => {
    state.child.stdin.off("drain", onDrain);
    state.child.stdin.off("error", onStdinFailure);
    state.child.stdin.off("close", onStdinFailure);
    state.child.off("exit", onStdinFailure);
    if (state.cleanupActiveDrainListeners === cleanupDrainListeners) {
      state.cleanupActiveDrainListeners = null;
    }
  };
  const onDrain = (): void => {
    cleanupDrainListeners();
  };
  const onStdinFailure = (): void => {
    cleanupDrainListeners();
    if (state.shuttingDown || state.poisonedReason !== null) {
      return;
    }
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_PROCESS_CRASHED",
        `Engine subprocess stdin closed while writing request.${formatStderrDiagnostic(state)}`,
        false
      )
    );
  };

  state.cleanupActiveDrainListeners = cleanupDrainListeners;
  state.child.stdin.once("drain", onDrain);
  state.child.stdin.once("error", onStdinFailure);
  state.child.stdin.once("close", onStdinFailure);
  state.child.once("exit", onStdinFailure);
}

/** Pumps the next queued request onto `child.stdin` with drain/timeout/exit racing. */
function pumpTransportQueue(state: StdioTransportState): void {
  if (state.inFlight !== null || state.pendingQueue.length === 0 || state.shuttingDown) {
    return;
  }
  if (state.poisonedReason !== null) {
    rejectAllPendingRequests(state, state.poisonedReason);
    return;
  }

  const nextRequest = state.pendingQueue.shift()!;
  const timerHandle = setTimeout(() => {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_TIMEOUT",
        `Engine subprocess request timed out after ${nextRequest.timeoutMs} ms.`,
        false
      )
    );
  }, nextRequest.timeoutMs);

  state.inFlight = { request: nextRequest, timerHandle };

  try {
    const flushedImmediately = state.child.stdin.write(nextRequest.linePayload, "utf8");
    if (!flushedImmediately) {
      attachStdinDrainListeners(state);
    }
  } catch {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_PROCESS_CRASHED",
        `Failed writing request to engine subprocess stdin.${formatStderrDiagnostic(state)}`,
        false
      )
    );
  }
}

/** Delivers one complete raw newline-terminated stdout frame to the in-flight caller without pumping yet. */
function handleCompletedStdoutFrame(state: StdioTransportState, frameBytes: Buffer): void {
  if (state.shuttingDown) {
    return;
  }
  if (state.inFlight === null) {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_TRANSPORT_ERROR",
        "Received unsolicited stdout frame from engine subprocess while idle.",
        false
      )
    );
    return;
  }

  let decodedLine: string;
  try {
    decodedLine = STRICT_UTF8_DECODER.decode(frameBytes);
  } catch {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_TRANSPORT_ERROR",
        "Engine subprocess emitted invalid UTF-8 bytes on stdout.",
        false
      )
    );
    return;
  }

  const parsed = parseJsonSafely(decodedLine);
  if (!parsed.ok) {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_TRANSPORT_ERROR",
        "Engine subprocess emitted malformed JSON on stdout.",
        false
      )
    );
    return;
  }

  const envelope = validateWireResponseEnvelope(parsed.value);
  if (!envelope.ok) {
    poisonAndKillTransport(state, envelope.error);
    return;
  }

  if (state.cleanupActiveDrainListeners !== null) {
    const cleanup = state.cleanupActiveDrainListeners;
    state.cleanupActiveDrainListeners = null;
    cleanup();
  }
  const completed = state.inFlight;
  state.inFlight = null;
  clearTimeout(completed.timerHandle);
  completed.request.resolve(envelope);
}

/** Frames raw stdout chunks, rejecting oversized frames and unsolicited trailing bytes before pumping. */
function handleStdoutDataChunk(state: StdioTransportState, chunk: Buffer): void {
  if (chunk.length === 0 || state.shuttingDown || state.poisonedReason !== null) {
    return;
  }
  if (state.inFlight === null) {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_TRANSPORT_ERROR",
        "Received unsolicited stdout bytes from engine subprocess while idle.",
        false
      )
    );
    return;
  }

  const newlineIndex = chunk.indexOf(0x0a);
  if (newlineIndex < 0) {
    state.stdoutBufferedBytes += chunk.length;
    if (state.stdoutBufferedBytes > MAX_STDIO_LINE_BYTES) {
      poisonAndKillTransport(
        state,
        createOrchestratorError(
          "ENGINE_TRANSPORT_ERROR",
          `Engine stdout frame exceeded MAX_STDIO_LINE_BYTES (${MAX_STDIO_LINE_BYTES}).`,
          false
        )
      );
      return;
    }
    state.stdoutChunks.push(chunk);
    return;
  }

  const lineSlice = chunk.subarray(0, newlineIndex);
  const totalLineBytes = state.stdoutBufferedBytes + lineSlice.length;
  if (totalLineBytes > MAX_STDIO_LINE_BYTES) {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_TRANSPORT_ERROR",
        `Engine stdout frame exceeded MAX_STDIO_LINE_BYTES (${MAX_STDIO_LINE_BYTES}).`,
        false
      )
    );
    return;
  }

  const fullFrame =
    state.stdoutChunks.length === 0
      ? lineSlice
      : Buffer.concat([...state.stdoutChunks, lineSlice], totalLineBytes);
  state.stdoutChunks = [];
  state.stdoutBufferedBytes = 0;

  handleCompletedStdoutFrame(state, fullFrame);
  if (state.poisonedReason !== null || state.shuttingDown) {
    return;
  }
  // Because RPC dispatch is strictly serialized one-request-in-flight, any trailing bytes
  // in the same chunk after the response newline arrived before Request 2 was ever written.
  if (newlineIndex + 1 < chunk.length) {
    poisonAndKillTransport(
      state,
      createOrchestratorError(
        "ENGINE_TRANSPORT_ERROR",
        "Received unsolicited trailing stdout bytes from engine subprocess.",
        false
      )
    );
    return;
  }

  pumpTransportQueue(state);
}

/** Attaches `stdout`, `stderr`, `stdin`, `error`, and `exit` listeners onto `state.child`. */
function attachChildProcessListeners(state: StdioTransportState): void {
  const handlePipeError = (streamLabel: string): void => {
    if (!state.shuttingDown && state.poisonedReason === null) {
      poisonAndKillTransport(
        state,
        createOrchestratorError(
          "ENGINE_PROCESS_CRASHED",
          `Engine subprocess ${streamLabel} pipe error.${formatStderrDiagnostic(state)}`,
          false
        )
      );
    }
  };

  state.child.stderr.on("data", (chunk: Buffer) => {
    const combined = Buffer.concat([state.stderrTail, chunk]);
    state.stderrTail =
      combined.length > MAX_STDERR_TAIL_BYTES
        ? Buffer.from(combined.subarray(combined.length - MAX_STDERR_TAIL_BYTES))
        : combined;
  });

  state.child.stderr.on("error", () => {
    handlePipeError("stderr");
  });

  state.child.stdin.on("error", () => {
    handlePipeError("stdin");
  });

  state.child.stdout.on("data", (chunk: Buffer) => {
    handleStdoutDataChunk(state, chunk);
  });

  state.child.stdout.on("error", () => {
    handlePipeError("stdout");
  });

  state.child.on("error", () => {
    state.childExited = true;
    state.unregisterProcessListeners();
    if (!state.shuttingDown) {
      poisonAndKillTransport(
        state,
        createOrchestratorError(
          "ENGINE_PROCESS_CRASHED",
          `Engine subprocess failed to run.${formatStderrDiagnostic(state)}`,
          false
        )
      );
    }
  });

  state.child.once("exit", (exitCode, signalCode) => {
    state.childExited = true;
    state.unregisterProcessListeners();
    if (!state.shuttingDown && state.poisonedReason === null) {
      const exitDetail =
        signalCode !== null
          ? `terminated by signal ${signalCode}`
          : `exited unexpectedly with code ${exitCode ?? "unknown"}`;
      poisonAndKillTransport(
        state,
        createOrchestratorError(
          "ENGINE_PROCESS_CRASHED",
          `open-hex-stdio-host ${exitDetail}${formatStderrDiagnostic(state)}`,
          false
        )
      );
    }
  });
}

/** Registers synchronous `process.on("exit")` kill cleanup plus optional `SIGINT`/`SIGTERM` hooks. */
function registerProcessSignalCleanup(
  child: ChildProcessWithoutNullStreams,
  installSignalHandlers: boolean
): () => void {
  const onProcessExit = (): void => {
    forceKillChild(child);
  };
  process.on("exit", onProcessExit);

  let onSigint: (() => void) | null = null;
  let onSigterm: (() => void) | null = null;

  const unregister = (): void => {
    process.off("exit", onProcessExit);
    if (onSigint !== null) {
      process.off("SIGINT", onSigint);
      onSigint = null;
    }
    if (onSigterm !== null) {
      process.off("SIGTERM", onSigterm);
      onSigterm = null;
    }
  };

  if (installSignalHandlers) {
    onSigint = (): void => {
      forceKillChild(child);
      unregister();
      process.kill(process.pid, "SIGINT");
    };
    onSigterm = (): void => {
      forceKillChild(child);
      unregister();
      process.kill(process.pid, "SIGTERM");
    };
    process.on("SIGINT", onSigint);
    process.on("SIGTERM", onSigterm);
  }

  return unregister;
}

/** Pre-validates outbound framing ceilings and enqueues one serialized JSON-line request. */
async function sendStdioTransportRequest(
  state: StdioTransportState,
  request: EngineTransportRequest,
  timeoutOverrideMs?: number
): Promise<OrchestratorResult<EngineTransportResponse>> {
  if (state.shuttingDown) {
    return errorResult("ENGINE_TRANSPORT_ERROR", "Stdio engine transport has been shut down.", false);
  }
  if (state.poisonedReason !== null) {
    return { ok: false, error: state.poisonedReason };
  }

  // Pre-send framing checks fail closed without poisoning the live child subprocess.
  if (request.op === "init_match" && request.source.kind === "open_hex_archive_base64") {
    const decodedSize = computeBase64DecodedByteLength(request.source.openhex_base64);
    if (decodedSize > MAX_OPENHEX_BASE64_DECODED_BYTES) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `open_hex_archive_base64 payload exceeds MAX_OPENHEX_BASE64_DECODED_BYTES (${MAX_OPENHEX_BASE64_DECODED_BYTES}).`,
        false
      );
    }
  }

  const linePayload = `${JSON.stringify(request)}\n`;
  if (Buffer.byteLength(linePayload, "utf8") > MAX_STDIO_LINE_BYTES) {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      `Outbound stdio JSON-line frame exceeds MAX_STDIO_LINE_BYTES (${MAX_STDIO_LINE_BYTES}).`,
      false
    );
  }

  return await new Promise<OrchestratorResult<EngineTransportResponse>>((resolve) => {
    state.pendingQueue.push({
      linePayload,
      timeoutMs: timeoutOverrideMs ?? state.requestTimeoutMs,
      resolve
    });
    pumpTransportQueue(state);
  });
}

/** Gracefully shuts down the child subprocess, detaching drain/process/exit listeners cleanly. */
function shutdownStdioTransport(state: StdioTransportState): Promise<OrchestratorResult<void>> {
  if (state.shutdownPromise !== null) {
    return state.shutdownPromise;
  }
  state.shutdownPromise = (async () => {
    state.shuttingDown = true;
    state.unregisterProcessListeners();

    const shutdownError = createOrchestratorError(
      "ENGINE_TRANSPORT_ERROR",
      "Stdio engine transport is shutting down.",
      false
    );
    rejectAllPendingRequests(state, shutdownError);

    if (state.childExited || state.poisonedReason !== null) {
      forceKillChild(state.child);
      return okResult(undefined);
    }

    await new Promise<void>((resolve) => {
      let settled = false;
      const finish = (): void => {
        if (settled) {
          return;
        }
        settled = true;
        clearTimeout(killTimer);
        state.child.off("exit", finish);
        resolve();
      };
      const killTimer = setTimeout(() => {
        forceKillChild(state.child);
        finish();
      }, SHUTDOWN_GRACE_MS);

      state.child.once("exit", finish);
      try {
        state.child.stdin.write(`${JSON.stringify({ op: "shutdown" })}\n`, "utf8");
        state.child.stdin.end();
      } catch {
        forceKillChild(state.child);
        finish();
      }
    });

    return okResult(undefined);
  })();

  return state.shutdownPromise;
}

/** Validates startup options, timeouts, and binary location prior to spawning `open-hex-stdio-host`. */
function validateStdioLaunchConfig(options: StdioTransportOptions): OrchestratorResult<{
  readonly binaryPath: string;
  readonly engineArgs: readonly string[];
  readonly startupTimeoutMs: number;
  readonly requestTimeoutMs: number;
}> {
  const argsCheck = validateEngineArgs(options.engineArgs);
  if (!argsCheck.ok) {
    return argsCheck;
  }
  const startupTimeoutMs = options.startupTimeoutMs ?? DEFAULT_STDIO_STARTUP_TIMEOUT_MS;
  const requestTimeoutMs = options.requestTimeoutMs ?? DEFAULT_STDIO_REQUEST_TIMEOUT_MS;
  if (!isSafeIntegerInRange(startupTimeoutMs, 1, MAX_INT32_TIMEOUT_MS)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `startupTimeoutMs must be an integer in 1..=${MAX_INT32_TIMEOUT_MS}.`,
      false
    );
  }
  if (!isSafeIntegerInRange(requestTimeoutMs, 1, MAX_INT32_TIMEOUT_MS)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `requestTimeoutMs must be an integer in 1..=${MAX_INT32_TIMEOUT_MS}.`,
      false
    );
  }
  const binaryResult = resolveStdioHostBinary({
    engineBin: options.engineBin,
    env: options.env,
    workspaceRoot: options.workspaceRoot
  });
  if (!binaryResult.ok) {
    return binaryResult;
  }
  return okResult({
    binaryPath: binaryResult.value,
    engineArgs: argsCheck.value,
    startupTimeoutMs,
    requestTimeoutMs
  });
}

/** Performs the startup `abi_version` handshake and tears down the child immediately on failure. */
async function performStartupAbiHandshake(
  state: StdioTransportState,
  startupTimeoutMs: number
): Promise<OrchestratorResult<void>> {
  const startupResponse = await sendStdioTransportRequest(
    state,
    { op: "abi_version" },
    startupTimeoutMs
  );
  if (!startupResponse.ok) {
    state.shuttingDown = true;
    state.unregisterProcessListeners();
    forceKillChild(state.child);
    return startupResponse;
  }
  if (
    startupResponse.value.kind !== "abi_version" ||
    startupResponse.value.abi_version !== PROTOCOL_ABI_VERSION
  ) {
    const receivedAbi =
      startupResponse.value.kind === "abi_version"
        ? formatUntrustedPrimitiveSafely(startupResponse.value.abi_version)
        : "unknown";
    state.shuttingDown = true;
    state.unregisterProcessListeners();
    forceKillChild(state.child);
    return errorResult(
      "ABI_VERSION_MISMATCH",
      `open-hex-stdio-host ABI "${receivedAbi}" does not match expected "${PROTOCOL_ABI_VERSION}".`,
      false
    );
  }
  return okResult(undefined);
}

/**
 * Spawns `open-hex-stdio-host` with `{ shell: false }`, performs the startup
 * `abi_version` handshake against `PROTOCOL_ABI_VERSION`, and returns a serialized,
 * fail-closed `EngineTransport` (`design.md` §2.3.4).
 *
 * `options.env` governs binary lookup exclusively and is never forwarded into
 * `child_process.spawn` (`REV-034`). Both `startupTimeoutMs` and `requestTimeoutMs`
 * are bounded to `1..=2_147_483_647` ms to prevent 32-bit timer wraparound.
 *
 * @param options - Binary path, verbatim `engineArgs`, timeouts, and signal handler opt-in.
 * @returns Connected `EngineTransport` on success, or structured configuration/startup error.
 */
export async function createStdioEngineTransport(
  options: StdioTransportOptions = {}
): Promise<OrchestratorResult<EngineTransport>> {
  const launchConfigResult = validateStdioLaunchConfig(options);
  if (!launchConfigResult.ok) {
    return launchConfigResult;
  }
  const launchConfig = launchConfigResult.value;

  let child: ChildProcessWithoutNullStreams;
  try {
    // REV-034: inherit ambient process.env (never forward options.env) and pass shell: false.
    child = spawn(launchConfig.binaryPath, [...launchConfig.engineArgs], {
      stdio: ["pipe", "pipe", "pipe"],
      shell: false
    });
  } catch {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "Failed to spawn open-hex-stdio-host subprocess.",
      false
    );
  }

  const state: StdioTransportState = {
    child,
    requestTimeoutMs: launchConfig.requestTimeoutMs,
    unregisterProcessListeners: registerProcessSignalCleanup(
      child,
      options.installSignalHandlers === true
    ),
    poisonedReason: null,
    shuttingDown: false,
    shutdownPromise: null,
    childExited: false,
    stderrTail: Buffer.alloc(0),
    stdoutChunks: [],
    stdoutBufferedBytes: 0,
    inFlight: null,
    pendingQueue: [],
    cleanupActiveDrainListeners: null
  };
  attachChildProcessListeners(state);

  const handshakeResult = await performStartupAbiHandshake(state, launchConfig.startupTimeoutMs);
  if (!handshakeResult.ok) {
    return handshakeResult;
  }

  const rpcMethods = buildEngineTransportRpcMethods((request) =>
    sendStdioTransportRequest(state, request)
  );
  const transport: EngineTransport = {
    runtimeKind: "stdio",
    get isPoisoned(): boolean {
      return state.poisonedReason !== null;
    },
    /** Permanently poisons this transport and terminates the child subprocess. */
    poison(reason: OrchestratorError): void {
      poisonAndKillTransport(state, reason);
    },
    ...rpcMethods,
    shutdown: () => shutdownStdioTransport(state)
  };
  return okResult(transport);
}
