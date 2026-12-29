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
import {
  buildEngineTransportRpcMethods,
  validateWireResponseEnvelope
} from "../../dist/browser/engine_wire.js";
import {
  createOrchestratorError,
  errorResult,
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

/** Checks whether `candidatePath` exists and is a regular file (or symlink to regular file). */
function isExistingExecutableFile(candidatePath: string): boolean {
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
    if (isExistingExecutableFile(explicitPath)) {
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
    const trimmedEnvPath = environmentBinary.trim();
    if (isExistingExecutableFile(trimmedEnvPath)) {
      return okResult(trimmedEnvPath);
    }
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      `OPEN_HEX_ENGINE_BIN target not found at "${trimmedEnvPath}".`,
      false
    );
  }

  const workspaceRoot = options?.workspaceRoot ?? resolveWorkspaceRoot();
  const binaryFilename =
    process.platform === "win32" ? "open-hex-stdio-host.exe" : "open-hex-stdio-host";
  const releaseCandidate = path.join(workspaceRoot, "target", "release", binaryFilename);
  if (isExistingExecutableFile(releaseCandidate)) {
    return okResult(releaseCandidate);
  }
  const debugCandidate = path.join(workspaceRoot, "target", "debug", binaryFilename);
  if (isExistingExecutableFile(debugCandidate)) {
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

/**
 * Spawns `open-hex-stdio-host` with `{ shell: false }`, performs the startup
 * `abi_version` handshake against `PROTOCOL_ABI_VERSION`, and returns a serialized,
 * fail-closed `EngineTransport` (`design.md` §2.3.4).
 *
 * `options.env` governs binary lookup exclusively and is never forwarded into
 * `child_process.spawn` (`REV-034`).
 *
 * @param options - Binary path, verbatim `engineArgs`, timeouts, and signal handler opt-in.
 * @returns Connected `EngineTransport` on success, or structured configuration/startup error.
 */
export async function createStdioEngineTransport(
  options: StdioTransportOptions = {}
): Promise<OrchestratorResult<EngineTransport>> {
  const argsCheck = validateEngineArgs(options.engineArgs);
  if (!argsCheck.ok) {
    return argsCheck;
  }
  const startupTimeoutMs = options.startupTimeoutMs ?? DEFAULT_STDIO_STARTUP_TIMEOUT_MS;
  const requestTimeoutMs = options.requestTimeoutMs ?? DEFAULT_STDIO_REQUEST_TIMEOUT_MS;
  if (!isSafeIntegerInRange(startupTimeoutMs, 1, Number.MAX_SAFE_INTEGER)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "startupTimeoutMs must be a positive integer.",
      false
    );
  }
  if (!isSafeIntegerInRange(requestTimeoutMs, 1, Number.MAX_SAFE_INTEGER)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "requestTimeoutMs must be a positive integer.",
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

  let child: ChildProcessWithoutNullStreams;
  try {
    // REV-034: inherit ambient process.env (never forward options.env) and pass shell: false.
    child = spawn(binaryResult.value, [...argsCheck.value], {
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

  let poisonedReason: OrchestratorError | null = null;
  let shuttingDown = false;
  let shutdownPromise: Promise<OrchestratorResult<void>> | null = null;
  let childExited = false;

  let stderrTail = Buffer.alloc(0);
  let stdoutChunks: Buffer[] = [];
  let stdoutBufferedBytes = 0;

  let inFlight: {
    readonly request: QueuedStdioRequest;
    readonly timerHandle: ReturnType<typeof setTimeout>;
  } | null = null;
  const pendingQueue: QueuedStdioRequest[] = [];

  /** Returns scrubbed bounded `stderr` tail diagnostics for crash messages. */
  const formatStderrDiagnostic = (): string => {
    if (stderrTail.length === 0) {
      return "";
    }
    const rawTail = stderrTail.toString("utf8").trim();
    if (rawTail.length === 0) {
      return "";
    }
    return ` (stderr: ${scrubSecrets(rawTail, {})})`;
  };

  /** Permanently poisons transport, kills child subprocess, and rejects all queued callers. */
  const poisonAndKill = (reason: OrchestratorError): void => {
    if (poisonedReason === null) {
      poisonedReason = reason;
    }
    forceKillChild(child);

    if (inFlight !== null) {
      const current = inFlight;
      inFlight = null;
      clearTimeout(current.timerHandle);
      current.request.resolve({ ok: false, error: poisonedReason });
    }
    const drained = pendingQueue.splice(0, pendingQueue.length);
    for (const waiter of drained) {
      waiter.resolve({ ok: false, error: poisonedReason });
    }
  };

  /** Pumps the next queued request onto `child.stdin` with drain/timeout/exit racing. */
  const pumpQueue = (): void => {
    if (inFlight !== null || pendingQueue.length === 0) {
      return;
    }
    if (poisonedReason !== null) {
      const drained = pendingQueue.splice(0, pendingQueue.length);
      for (const waiter of drained) {
        waiter.resolve({ ok: false, error: poisonedReason });
      }
      return;
    }

    const nextRequest = pendingQueue.shift()!;
    const timerHandle = setTimeout(() => {
      poisonAndKill(
        createOrchestratorError(
          "ENGINE_TIMEOUT",
          `Engine subprocess request timed out after ${nextRequest.timeoutMs} ms.`,
          false
        )
      );
    }, nextRequest.timeoutMs);

    inFlight = { request: nextRequest, timerHandle };

    try {
      const flushedImmediately = child.stdin.write(nextRequest.linePayload, "utf8");
      if (!flushedImmediately) {
        const onDrain = (): void => {
          cleanupDrainListeners();
        };
        const onStdinFailure = (): void => {
          cleanupDrainListeners();
          poisonAndKill(
            createOrchestratorError(
              "ENGINE_PROCESS_CRASHED",
              `Engine subprocess stdin closed while writing request.${formatStderrDiagnostic()}`,
              false
            )
          );
        };
        const cleanupDrainListeners = (): void => {
          child.stdin.off("drain", onDrain);
          child.stdin.off("error", onStdinFailure);
          child.stdin.off("close", onStdinFailure);
          child.off("exit", onStdinFailure);
        };
        child.stdin.once("drain", onDrain);
        child.stdin.once("error", onStdinFailure);
        child.stdin.once("close", onStdinFailure);
        child.once("exit", onStdinFailure);
      }
    } catch {
      poisonAndKill(
        createOrchestratorError(
          "ENGINE_PROCESS_CRASHED",
          `Failed writing request to engine subprocess stdin.${formatStderrDiagnostic()}`,
          false
        )
      );
    }
  };

  /** Delivers one complete raw newline-terminated stdout frame to the in-flight caller. */
  const handleCompletedStdoutFrame = (frameBytes: Buffer): void => {
    if (shuttingDown) {
      return;
    }
    if (inFlight === null) {
      poisonAndKill(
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
      poisonAndKill(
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
      poisonAndKill(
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
      poisonAndKill(envelope.error);
      return;
    }

    const completed = inFlight;
    inFlight = null;
    clearTimeout(completed.timerHandle);
    completed.request.resolve(envelope);
    pumpQueue();
  };

  child.stderr.on("data", (chunk: Buffer) => {
    const combined = Buffer.concat([stderrTail, chunk]);
    stderrTail =
      combined.length > MAX_STDERR_TAIL_BYTES
        ? combined.subarray(combined.length - MAX_STDERR_TAIL_BYTES)
        : combined;
  });

  child.stdin.on("error", () => {
    if (!shuttingDown && poisonedReason === null) {
      poisonAndKill(
        createOrchestratorError(
          "ENGINE_PROCESS_CRASHED",
          `Engine subprocess stdin pipe error.${formatStderrDiagnostic()}`,
          false
        )
      );
    }
  });

  child.stdout.on("data", (chunk: Buffer) => {
    if (shuttingDown || poisonedReason !== null) {
      return;
    }
    if (inFlight === null && chunk.length > 0) {
      poisonAndKill(
        createOrchestratorError(
          "ENGINE_TRANSPORT_ERROR",
          "Received unsolicited stdout bytes from engine subprocess while idle.",
          false
        )
      );
      return;
    }

    let offset = 0;
    while (offset < chunk.length) {
      const newlineIndex = chunk.indexOf(0x0a, offset);
      if (newlineIndex < 0) {
        const remainingSlice = chunk.subarray(offset);
        stdoutBufferedBytes += remainingSlice.length;
        if (stdoutBufferedBytes > MAX_STDIO_LINE_BYTES) {
          poisonAndKill(
            createOrchestratorError(
              "ENGINE_TRANSPORT_ERROR",
              `Engine stdout frame exceeded MAX_STDIO_LINE_BYTES (${MAX_STDIO_LINE_BYTES}).`,
              false
            )
          );
          return;
        }
        stdoutChunks.push(remainingSlice);
        break;
      }

      const lineSlice = chunk.subarray(offset, newlineIndex);
      const totalLineBytes = stdoutBufferedBytes + lineSlice.length;
      if (totalLineBytes > MAX_STDIO_LINE_BYTES) {
        poisonAndKill(
          createOrchestratorError(
            "ENGINE_TRANSPORT_ERROR",
            `Engine stdout frame exceeded MAX_STDIO_LINE_BYTES (${MAX_STDIO_LINE_BYTES}).`,
            false
          )
        );
        return;
      }

      const fullFrame =
        stdoutChunks.length === 0
          ? lineSlice
          : Buffer.concat([...stdoutChunks, lineSlice], totalLineBytes);
      stdoutChunks = [];
      stdoutBufferedBytes = 0;
      offset = newlineIndex + 1;

      handleCompletedStdoutFrame(fullFrame);
      if (poisonedReason !== null || shuttingDown) {
        return;
      }
      if (offset < chunk.length && inFlight === null) {
        poisonAndKill(
          createOrchestratorError(
            "ENGINE_TRANSPORT_ERROR",
            "Received unsolicited trailing stdout bytes from engine subprocess.",
            false
          )
        );
        return;
      }
    }
  });

  child.on("error", () => {
    childExited = true;
    if (!shuttingDown) {
      poisonAndKill(
        createOrchestratorError(
          "ENGINE_PROCESS_CRASHED",
          `Engine subprocess failed to run.${formatStderrDiagnostic()}`,
          false
        )
      );
    }
  });

  child.on("exit", (exitCode, signalCode) => {
    childExited = true;
    if (!shuttingDown && poisonedReason === null) {
      const detail =
        signalCode !== null
          ? `terminated by signal ${signalCode}`
          : `exited unexpectedly with code ${exitCode ?? "unknown"}`;
      poisonAndKill(
        createOrchestratorError(
          "ENGINE_PROCESS_CRASHED",
          `open-hex-stdio-host ${detail}${formatStderrDiagnostic()}`,
          false
        )
      );
    }
  });

  // Process lifecycle listener registration (strictly synchronous kill on exit; opt-in signals).
  const onProcessExit = (): void => {
    forceKillChild(child);
  };
  process.on("exit", onProcessExit);

  let onSigint: (() => void) | null = null;
  let onSigterm: (() => void) | null = null;
  const unregisterProcessListeners = (): void => {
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

  if (options.installSignalHandlers === true) {
    onSigint = (): void => {
      forceKillChild(child);
      unregisterProcessListeners();
      process.kill(process.pid, "SIGINT");
    };
    onSigterm = (): void => {
      forceKillChild(child);
      unregisterProcessListeners();
      process.kill(process.pid, "SIGTERM");
    };
    process.on("SIGINT", onSigint);
    process.on("SIGTERM", onSigterm);
  }

  /** Pre-validates framing ceilings and enqueues one serialized JSON-line request. */
  const sendRequest = async (
    request: EngineTransportRequest,
    timeoutOverrideMs?: number
  ): Promise<OrchestratorResult<EngineTransportResponse>> => {
    if (shuttingDown) {
      return errorResult(
        "ENGINE_TRANSPORT_ERROR",
        "Stdio engine transport has been shut down.",
        false
      );
    }
    if (poisonedReason !== null) {
      return { ok: false, error: poisonedReason };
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
      pendingQueue.push({
        linePayload,
        timeoutMs: timeoutOverrideMs ?? requestTimeoutMs,
        resolve
      });
      pumpQueue();
    });
  };

  // Startup ABI handshake with startupTimeoutMs.
  const startupResponse = await sendRequest({ op: "abi_version" }, startupTimeoutMs);
  if (!startupResponse.ok) {
    shuttingDown = true;
    unregisterProcessListeners();
    forceKillChild(child);
    return startupResponse;
  }
  if (
    startupResponse.value.kind !== "abi_version" ||
    startupResponse.value.abi_version !== PROTOCOL_ABI_VERSION
  ) {
    const receivedAbi =
      startupResponse.value.kind === "abi_version" ? startupResponse.value.abi_version : "unknown";
    shuttingDown = true;
    unregisterProcessListeners();
    forceKillChild(child);
    return errorResult(
      "ABI_VERSION_MISMATCH",
      `open-hex-stdio-host ABI "${receivedAbi}" does not match expected "${PROTOCOL_ABI_VERSION}".`,
      false
    );
  }

  const rpcMethods = buildEngineTransportRpcMethods((request) => sendRequest(request));

  const transport: EngineTransport = {
    runtimeKind: "stdio",
    get isPoisoned(): boolean {
      return poisonedReason !== null;
    },
    poison(reason: OrchestratorError): void {
      poisonAndKill(reason);
    },
    ...rpcMethods,

    shutdown(): Promise<OrchestratorResult<void>> {
      if (shutdownPromise !== null) {
        return shutdownPromise;
      }
      shutdownPromise = (async () => {
        shuttingDown = true;
        unregisterProcessListeners();

        const shutdownError = createOrchestratorError(
          "ENGINE_TRANSPORT_ERROR",
          "Stdio engine transport is shutting down.",
          false
        );
        if (inFlight !== null) {
          const current = inFlight;
          inFlight = null;
          clearTimeout(current.timerHandle);
          current.request.resolve({ ok: false, error: shutdownError });
        }
        const drained = pendingQueue.splice(0, pendingQueue.length);
        for (const waiter of drained) {
          waiter.resolve({ ok: false, error: shutdownError });
        }

        if (childExited || poisonedReason !== null) {
          forceKillChild(child);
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
            resolve();
          };
          const killTimer = setTimeout(() => {
            forceKillChild(child);
            finish();
          }, SHUTDOWN_GRACE_MS);

          child.once("exit", finish);
          try {
            child.stdin.write(`${JSON.stringify({ op: "shutdown" })}\n`, "utf8");
            child.stdin.end();
          } catch {
            forceKillChild(child);
            finish();
          }
        });

        return okResult(undefined);
      })();

      return shutdownPromise;
    }
  };

  return okResult(transport);
}
