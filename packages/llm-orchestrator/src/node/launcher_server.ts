/**
 * Deterministic `127.0.0.1` local launcher server serving static UI assets with
 * canonical `path.relative` containment, unified `GET /api/scenario.openhex`
 * (archive and coalesced on-the-fly directory packing), and same-origin
 * `POST /api/llm/proxy` (`design.md` §2.3.3; covers `G-4`, `INV-6`).
 */

import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import {
  DEFAULT_CALL_TIMEOUT_MS,
  DEFAULT_LAUNCHER_HOST,
  DEFAULT_LAUNCHER_PORT,
  DEFAULT_PROXY_MAX_REQUEST_BYTES,
  DEFAULT_PROXY_MAX_RESPONSE_BYTES,
  type LocalLauncherHandle,
  type LocalLauncherOptions,
  MAX_ARCHIVE_COMPRESSED_BYTES,
  MAX_CALL_TIMEOUT_MS,
  type OrchestratorResult
} from "@open-hex/llm-orchestrator";
import {
  createOrchestratorError,
  errorResult,
  isSafeIntegerInRange,
  okResult
} from "../../dist/browser/shared_helpers.js";
import { handleProxyLlmRequest, writeProxyErrorResponse } from "./launcher_proxy.js";
import { packScenarioDirToOpenHexBytes } from "./scenario_zip_packer.js";
import {
  resolveDefaultScenarioDirectory,
  resolveDefaultWebDistDirectory
} from "./workspace_paths.js";

/** Static asset MIME types keyed by lowercased file extension. */
const STATIC_MIME_TYPES: Readonly<Record<string, string>> = {
  ".wasm": "application/wasm",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png"
};

/** Drain timeout in milliseconds before `close()` escalates to `closeAllConnections()`. */
const CLOSE_DRAIN_TIMEOUT_MS = 150;

/** Extracts a POSIX errno string code from an unknown error. */
function getErrorCode(caughtError: unknown): string {
  if (typeof caughtError === "object" && caughtError !== null && "code" in caughtError) {
    const code = (caughtError as { readonly code?: unknown }).code;
    return typeof code === "string" ? code : "";
  }
  return "";
}

/** Sends a concise plain-text or JSON error response without leaking internal paths. */
function writeJsonStatus(
  response: http.ServerResponse,
  statusCode: number,
  payload: unknown,
  extraHeaders?: Record<string, string>
): void {
  if (response.writableEnded || response.destroyed) {
    return;
  }
  const body = JSON.stringify(payload);
  response.writeHead(statusCode, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(body, "utf8"),
    ...(extraHeaders ?? {})
  });
  response.end(body);
}

/** Validates `LocalLauncherOptions` fail-closed against §2.2.3 & §2.3.3 rules. */
function validateLauncherOptions(options: LocalLauncherOptions): OrchestratorResult<{
  readonly port: number;
  readonly callTimeoutMs: number;
  readonly proxyMaxRequestBytes: number;
  readonly proxyMaxResponseBytes: number;
  readonly webDistDir: string;
  readonly scenarioDir: string | null;
  readonly scenarioArchivePath: string | null;
  readonly fetchFn: typeof fetch;
}> {
  if (options.host !== undefined && options.host !== DEFAULT_LAUNCHER_HOST) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Local launcher host must equal "${DEFAULT_LAUNCHER_HOST}".`,
      false
    );
  }
  const port = options.port ?? DEFAULT_LAUNCHER_PORT;
  if (!isSafeIntegerInRange(port, 1024, 65535)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Launcher port must be an integer in 1024..=65535.",
      false
    );
  }
  const callTimeoutMs = options.callTimeoutMs ?? DEFAULT_CALL_TIMEOUT_MS;
  if (!isSafeIntegerInRange(callTimeoutMs, 1, MAX_CALL_TIMEOUT_MS)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Launcher callTimeoutMs must be an integer in 1..=${MAX_CALL_TIMEOUT_MS}.`,
      false
    );
  }
  const proxyMaxRequestBytes = options.proxyMaxRequestBytes ?? DEFAULT_PROXY_MAX_REQUEST_BYTES;
  if (!isSafeIntegerInRange(proxyMaxRequestBytes, 1, Number.MAX_SAFE_INTEGER)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyMaxRequestBytes must be a positive integer.",
      false
    );
  }
  const proxyMaxResponseBytes = options.proxyMaxResponseBytes ?? DEFAULT_PROXY_MAX_RESPONSE_BYTES;
  if (!isSafeIntegerInRange(proxyMaxResponseBytes, 1, Number.MAX_SAFE_INTEGER)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyMaxResponseBytes must be a positive integer.",
      false
    );
  }
  if (options.scenarioDir !== undefined && options.scenarioArchivePath !== undefined) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "scenarioDir and scenarioArchivePath are mutually exclusive.",
      false
    );
  }

  let webDistDir: string;
  if (options.webDistDir !== undefined) {
    try {
      const stat = fs.statSync(options.webDistDir);
      if (!stat.isDirectory()) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "Explicit webDistDir is not a directory.",
          false
        );
      }
    } catch {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Explicit webDistDir does not exist.",
        false
      );
    }
    webDistDir = options.webDistDir;
  } else {
    webDistDir = resolveDefaultWebDistDirectory();
  }

  let scenarioDir: string | null = null;
  let scenarioArchivePath: string | null = null;
  if (options.scenarioDir !== undefined) {
    try {
      const stat = fs.lstatSync(options.scenarioDir);
      if (stat.isSymbolicLink() || !stat.isDirectory()) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "Explicit scenarioDir must be a non-symlink directory.",
          false
        );
      }
    } catch {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Explicit scenarioDir does not exist.",
        false
      );
    }
    scenarioDir = options.scenarioDir;
  } else if (options.scenarioArchivePath !== undefined) {
    try {
      const stat = fs.lstatSync(options.scenarioArchivePath);
      if (stat.isSymbolicLink() || !stat.isFile()) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "Explicit scenarioArchivePath must be a regular non-symlink file.",
          false
        );
      }
    } catch {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Explicit scenarioArchivePath does not exist.",
        false
      );
    }
    scenarioArchivePath = options.scenarioArchivePath;
  } else {
    scenarioDir = resolveDefaultScenarioDirectory();
  }

  return okResult({
    port,
    callTimeoutMs,
    proxyMaxRequestBytes,
    proxyMaxResponseBytes,
    webDistDir,
    scenarioDir,
    scenarioArchivePath,
    fetchFn: options.fetchFn ?? fetch
  });
}

/** Validates and reads a pre-packed `.openhex` archive file checking ZIP magic and size cap. */
async function readValidatedArchiveBytes(
  archivePath: string
): Promise<OrchestratorResult<Buffer>> {
  let stat: fs.Stats;
  try {
    stat = await fs.promises.lstat(archivePath);
  } catch {
    return errorResult("SCENARIO_ARCHIVE_ERROR", "Scenario archive file not found.", false);
  }
  if (stat.isSymbolicLink() || !stat.isFile()) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario archive path must be a regular non-symlink file.",
      false
    );
  }
  if (stat.size < 4 || stat.size > MAX_ARCHIVE_COMPRESSED_BYTES) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario archive size is outside valid ZIP bounds.",
      false
    );
  }

  let bytes: Buffer;
  try {
    bytes = await fs.promises.readFile(archivePath);
  } catch {
    return errorResult("SCENARIO_ARCHIVE_ERROR", "Failed to read scenario archive file.", false);
  }
  if (
    bytes.length < 4 ||
    bytes[0] !== 0x50 ||
    bytes[1] !== 0x4b ||
    bytes[2] !== 0x03 ||
    bytes[3] !== 0x04
  ) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario archive does not begin with a valid ZIP local header (PK\\x03\\x04).",
      false
    );
  }
  return okResult(bytes);
}

/** Handles `GET`/`HEAD /api/scenario.openhex` for both archive mode and coalesced directory mode. */
async function handleScenarioEndpoint(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  state: {
    readonly scenarioDir: string | null;
    readonly scenarioArchivePath: string | null;
    inFlightPackPromise: Promise<OrchestratorResult<Uint8Array>> | null;
    cachedPackedBytes: Buffer | null;
  }
): Promise<void> {
  if (request.method !== "GET" && request.method !== "HEAD") {
    writeJsonStatus(response, 405, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Method not allowed.", false)
    });
    return;
  }

  let archiveBuffer: Buffer;
  if (state.scenarioArchivePath !== null) {
    const readResult = await readValidatedArchiveBytes(state.scenarioArchivePath);
    if (!readResult.ok) {
      writeJsonStatus(response, 400, { error: readResult.error });
      return;
    }
    archiveBuffer = readResult.value;
  } else if (state.scenarioDir !== null) {
    if (!fs.existsSync(state.scenarioDir)) {
      writeJsonStatus(response, 404, {
        error: createOrchestratorError("SCENARIO_ARCHIVE_ERROR", "Scenario directory not found.", false)
      });
      return;
    }

    if (state.cachedPackedBytes !== null) {
      archiveBuffer = state.cachedPackedBytes;
    } else {
      if (state.inFlightPackPromise === null) {
        const packPromise = packScenarioDirToOpenHexBytes(state.scenarioDir);
        state.inFlightPackPromise = packPromise;
        packPromise.then(
          (result) => {
            if (!result.ok) {
              if (state.inFlightPackPromise === packPromise) {
                state.inFlightPackPromise = null;
              }
            } else {
              state.cachedPackedBytes = Buffer.from(result.value);
            }
          },
          () => {
            if (state.inFlightPackPromise === packPromise) {
              state.inFlightPackPromise = null;
            }
          }
        );
      }

      let packedResult: OrchestratorResult<Uint8Array>;
      try {
        packedResult = await state.inFlightPackPromise;
      } catch {
        state.inFlightPackPromise = null;
        writeJsonStatus(response, 500, {
          error: createOrchestratorError(
            "SCENARIO_ARCHIVE_ERROR",
            "Failed packing scenario directory into .openhex archive.",
            false
          )
        });
        return;
      }

      if (!packedResult.ok) {
        writeJsonStatus(response, 500, { error: packedResult.error });
        return;
      }
      archiveBuffer = Buffer.from(packedResult.value);
    }
  } else {
    writeJsonStatus(response, 404, {
      error: createOrchestratorError("SCENARIO_ARCHIVE_ERROR", "No scenario configured.", false)
    });
    return;
  }

  response.writeHead(200, {
    "Content-Type": "application/octet-stream",
    "Content-Length": archiveBuffer.length
  });
  if (request.method === "HEAD") {
    response.end();
  } else {
    response.end(archiveBuffer);
  }
}

/** Handles static asset `GET`/`HEAD` requests enforcing strict URL syntax and canonical containment. */
function handleStaticAssetRequest(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  webDistDir: string
): void {
  if (request.method !== "GET" && request.method !== "HEAD") {
    writeJsonStatus(response, 405, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Method not allowed.", false)
    });
    return;
  }

  const rawUrl = request.url ?? "/";
  if (
    !rawUrl.startsWith("/") ||
    rawUrl.startsWith("//") ||
    rawUrl.includes("?") ||
    rawUrl.includes("#") ||
    rawUrl.includes("\\") ||
    rawUrl.includes("\0")
  ) {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Malformed static asset path.", false)
    });
    return;
  }

  const rawSegments = rawUrl.split("/");
  if (rawSegments.includes("..")) {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Parent traversal is forbidden.", false)
    });
    return;
  }

  // Decode raw URL before WHATWG `new URL` so encoded `%2e%2e` traversal is caught prior to dot normalization.
  let decodedRawUrl: string;
  try {
    decodedRawUrl = decodeURIComponent(rawUrl);
  } catch {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Malformed percent-encoding in URL.", false)
    });
    return;
  }
  if (
    decodedRawUrl.includes("\0") ||
    decodedRawUrl.includes("\\") ||
    decodedRawUrl.includes("?") ||
    decodedRawUrl.includes("#") ||
    decodedRawUrl.startsWith("//") ||
    decodedRawUrl.split("/").includes("..")
  ) {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Forbidden static asset path.", false)
    });
    return;
  }

  let parsedUrl: URL;
  try {
    parsedUrl = new URL(rawUrl, "http://127.0.0.1");
  } catch {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Invalid static asset URL.", false)
    });
    return;
  }

  let decodedPathname: string;
  try {
    decodedPathname = decodeURIComponent(parsedUrl.pathname);
  } catch {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Malformed percent-encoding in URL.", false)
    });
    return;
  }

  if (
    decodedPathname.includes("\0") ||
    decodedPathname.includes("\\") ||
    decodedPathname.split("/").includes("..")
  ) {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Forbidden static asset path.", false)
    });
    return;
  }

  const mappedPathname = decodedPathname === "/" ? "/index.html" : decodedPathname;
  if (!fs.existsSync(webDistDir)) {
    writeJsonStatus(response, 404, {
      error: createOrchestratorError("STORAGE_IO_ERROR", "Static UI assets are not available.", false)
    });
    return;
  }

  let realRoot: string;
  try {
    realRoot = fs.realpathSync(webDistDir);
  } catch {
    writeJsonStatus(response, 404, {
      error: createOrchestratorError("STORAGE_IO_ERROR", "Static UI root is unavailable.", false)
    });
    return;
  }

  const relativeRequestPath = mappedPathname.replace(/^\/+/, "");
  const candidatePath = path.join(realRoot, relativeRequestPath);

  let realTarget: string;
  try {
    realTarget = fs.realpathSync(candidatePath);
  } catch (caughtError) {
    const code = getErrorCode(caughtError);
    if (code === "ELOOP" || code === "EACCES") {
      writeJsonStatus(response, 403, {
        error: createOrchestratorError("PROXY_ORIGIN_FORBIDDEN", "Access forbidden.", false)
      });
      return;
    }
    writeJsonStatus(response, 404, {
      error: createOrchestratorError("STORAGE_IO_ERROR", "Static asset not found.", false)
    });
    return;
  }

  const relativeTarget = path.relative(realRoot, realTarget);
  if (
    relativeTarget === "" ||
    relativeTarget.startsWith("..") ||
    path.isAbsolute(relativeTarget)
  ) {
    writeJsonStatus(response, 403, {
      error: createOrchestratorError("PROXY_ORIGIN_FORBIDDEN", "Static path escaped root directory.", false)
    });
    return;
  }

  let fileStat: fs.Stats;
  try {
    fileStat = fs.statSync(realTarget);
  } catch {
    writeJsonStatus(response, 404, {
      error: createOrchestratorError("STORAGE_IO_ERROR", "Static asset not found.", false)
    });
    return;
  }
  if (!fileStat.isFile()) {
    writeJsonStatus(response, 404, {
      error: createOrchestratorError("STORAGE_IO_ERROR", "Requested static path is not a file.", false)
    });
    return;
  }

  let fileBytes: Buffer;
  try {
    fileBytes = fs.readFileSync(realTarget);
  } catch {
    writeJsonStatus(response, 403, {
      error: createOrchestratorError("PROXY_ORIGIN_FORBIDDEN", "Unable to read static asset.", false)
    });
    return;
  }

  const extension = path.extname(realTarget).toLowerCase();
  const contentType = STATIC_MIME_TYPES[extension] ?? "application/octet-stream";
  response.writeHead(200, {
    "Content-Type": contentType,
    "Content-Length": fileBytes.length
  });
  if (request.method === "HEAD") {
    response.end();
  } else {
    response.end(fileBytes);
  }
}

/**
 * Starts the deterministic `127.0.0.1` local launcher server serving static UI assets,
 * `/api/scenario.openhex`, and the same-origin `POST /api/llm/proxy` endpoint (`design.md` §2.3.3).
 *
 * @param options - Host, port, asset/scenario directories, proxy timeouts, and byte limits.
 * @returns Running `LocalLauncherHandle` on success, or `INVALID_CONFIGURATION` / `LAUNCHER_BIND_FAILED`.
 */
export async function startLocalLauncherServer(
  options: LocalLauncherOptions = {}
): Promise<OrchestratorResult<LocalLauncherHandle>> {
  const validatedResult = validateLauncherOptions(options);
  if (!validatedResult.ok) {
    return validatedResult;
  }
  const validated = validatedResult.value;
  const shutdownController = new AbortController();
  const scenarioState = {
    scenarioDir: validated.scenarioDir,
    scenarioArchivePath: validated.scenarioArchivePath,
    inFlightPackPromise: null as Promise<OrchestratorResult<Uint8Array>> | null,
    cachedPackedBytes: null as Buffer | null
  };

  let boundPort = validated.port;

  const server = http.createServer((request, response) => {
    const rawHost = request.headers.host;
    const expectedHost = `${DEFAULT_LAUNCHER_HOST}:${boundPort}`;
    const rawUrl = request.url ?? "/";

    if (rawHost !== expectedHost) {
      const hostError = createOrchestratorError(
        "PROXY_ORIGIN_FORBIDDEN",
        `Request Host header must equal "${expectedHost}".`,
        false
      );
      if (rawUrl === "/api/llm/proxy") {
        writeProxyErrorResponse(request, response, 403, hostError);
      } else {
        writeJsonStatus(response, 403, { error: hostError });
      }
      return;
    }

    if (rawUrl === "/api/llm/proxy") {
      void handleProxyLlmRequest(request, response, {
        boundPort,
        callTimeoutMs: validated.callTimeoutMs,
        proxyMaxRequestBytes: validated.proxyMaxRequestBytes,
        proxyMaxResponseBytes: validated.proxyMaxResponseBytes,
        fetchFn: validated.fetchFn,
        shutdownSignal: shutdownController.signal
      });
      return;
    }

    if (rawUrl === "/api/scenario.openhex") {
      void handleScenarioEndpoint(request, response, scenarioState);
      return;
    }

    handleStaticAssetRequest(request, response, validated.webDistDir);
  });

  // Deterministic Node 22 HTTP timeout ordering (RSK-138).
  server.keepAliveTimeout = 5_000;
  server.headersTimeout = 10_000;
  server.requestTimeout = validated.callTimeoutMs + 10_000;

  const bindResult = await new Promise<OrchestratorResult<number>>((resolve) => {
    const onError = (caughtError: NodeJS.ErrnoException): void => {
      server.off("listening", onListening);
      const code = caughtError.code ?? "";
      resolve(
        errorResult(
          "LAUNCHER_BIND_FAILED",
          code === "EADDRINUSE"
            ? `Port ${validated.port} is already in use on ${DEFAULT_LAUNCHER_HOST}.`
            : `Failed to bind local launcher on ${DEFAULT_LAUNCHER_HOST}:${validated.port}.`,
          false
        )
      );
    };
    const onListening = (): void => {
      server.off("error", onError);
      const address = server.address();
      const resolvedPort =
        address && typeof address !== "string" ? address.port : validated.port;
      resolve(okResult(resolvedPort));
    };
    server.once("error", onError);
    server.once("listening", onListening);
    server.listen(validated.port, DEFAULT_LAUNCHER_HOST);
  });

  if (!bindResult.ok) {
    return bindResult;
  }
  boundPort = bindResult.value;

  let closePromise: Promise<void> | null = null;
  const handle: LocalLauncherHandle = {
    url: `http://${DEFAULT_LAUNCHER_HOST}:${boundPort}`,
    port: boundPort,
    close(): Promise<void> {
      if (closePromise !== null) {
        return closePromise;
      }
      closePromise = new Promise<void>((resolve) => {
        shutdownController.abort();
        server.closeIdleConnections();
        const escalationTimer = setTimeout(() => {
          server.closeAllConnections();
        }, CLOSE_DRAIN_TIMEOUT_MS);
        escalationTimer.unref();

        server.close(() => {
          clearTimeout(escalationTimer);
          resolve();
        });
      });
      return closePromise;
    }
  };

  return okResult(handle);
}
