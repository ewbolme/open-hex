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
import {
  getErrnoCode,
  hasZipLocalFileSignature,
  isPathContainedWithinRoot
} from "./node_utils.js";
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

/** Validated runtime configuration resolved from `LocalLauncherOptions`. */
interface ValidatedLauncherOptions {
  readonly port: number;
  readonly callTimeoutMs: number;
  readonly proxyMaxRequestBytes: number;
  readonly proxyMaxResponseBytes: number;
  readonly webDistDir: string;
  readonly scenarioDir: string | null;
  readonly scenarioArchivePath: string | null;
  readonly fetchFn: typeof fetch;
}

/** Mutable scenario-packing cache state shared across concurrent `/api/scenario.openhex` requests. */
interface ScenarioEndpointState {
  readonly scenarioDir: string | null;
  readonly scenarioArchivePath: string | null;
  inFlightPackPromise: Promise<OrchestratorResult<Uint8Array>> | null;
  cachedPackedBytes: Buffer | null;
}

/** Sends a JSON status response with `X-Content-Type-Options: nosniff` without leaking internal paths. */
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
    "X-Content-Type-Options": "nosniff",
    ...(extraHeaders ?? {})
  });
  response.end(body);
}

/** Validates host, port, timeout, and request/response byte-cap bounds on `LocalLauncherOptions`. */
function validateLauncherNumericOptions(options: LocalLauncherOptions): OrchestratorResult<{
  readonly port: number;
  readonly callTimeoutMs: number;
  readonly proxyMaxRequestBytes: number;
  readonly proxyMaxResponseBytes: number;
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
  return okResult({ port, callTimeoutMs, proxyMaxRequestBytes, proxyMaxResponseBytes });
}

/** Validates explicit `webDistDir`, `scenarioDir`, and `scenarioArchivePath` options rejecting symlinks. */
function validateLauncherPaths(options: LocalLauncherOptions): OrchestratorResult<{
  readonly webDistDir: string;
  readonly scenarioDir: string | null;
  readonly scenarioArchivePath: string | null;
}> {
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
      if (!fs.statSync(options.webDistDir).isDirectory()) {
        return errorResult("INVALID_CONFIGURATION", "Explicit webDistDir is not a directory.", false);
      }
    } catch {
      return errorResult("INVALID_CONFIGURATION", "Explicit webDistDir does not exist.", false);
    }
    webDistDir = options.webDistDir;
  } else {
    webDistDir = resolveDefaultWebDistDirectory();
  }

  if (options.scenarioDir !== undefined) {
    const normalizedScenarioDir = path.resolve(options.scenarioDir);
    try {
      const directoryStat = fs.lstatSync(normalizedScenarioDir);
      if (directoryStat.isSymbolicLink() || !directoryStat.isDirectory()) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "Explicit scenarioDir must be a non-symlink directory.",
          false
        );
      }
    } catch {
      return errorResult("INVALID_CONFIGURATION", "Explicit scenarioDir does not exist.", false);
    }
    return okResult({ webDistDir, scenarioDir: normalizedScenarioDir, scenarioArchivePath: null });
  }

  if (options.scenarioArchivePath !== undefined) {
    const normalizedArchivePath = path.resolve(options.scenarioArchivePath);
    try {
      const archiveStat = fs.lstatSync(normalizedArchivePath);
      if (archiveStat.isSymbolicLink() || !archiveStat.isFile()) {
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
    return okResult({ webDistDir, scenarioDir: null, scenarioArchivePath: normalizedArchivePath });
  }

  return okResult({
    webDistDir,
    scenarioDir: resolveDefaultScenarioDirectory(),
    scenarioArchivePath: null
  });
}

/** Validates all `LocalLauncherOptions` fail-closed against §2.2.3 & §2.3.3 rules. */
function validateLauncherOptions(
  options: LocalLauncherOptions
): OrchestratorResult<ValidatedLauncherOptions> {
  const numericCheck = validateLauncherNumericOptions(options);
  if (!numericCheck.ok) {
    return numericCheck;
  }
  const pathCheck = validateLauncherPaths(options);
  if (!pathCheck.ok) {
    return pathCheck;
  }
  return okResult({
    ...numericCheck.value,
    ...pathCheck.value,
    fetchFn: options.fetchFn ?? fetch
  });
}

/** Validates and reads a pre-packed `.openhex` archive file checking ZIP magic and size cap. */
async function readValidatedArchiveBytes(
  archivePath: string
): Promise<OrchestratorResult<Buffer>> {
  const normalizedArchivePath = path.resolve(archivePath);
  let archiveStat: fs.Stats;
  try {
    archiveStat = await fs.promises.lstat(normalizedArchivePath);
  } catch {
    return errorResult("SCENARIO_ARCHIVE_ERROR", "Scenario archive file not found.", false);
  }
  if (archiveStat.isSymbolicLink() || !archiveStat.isFile()) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario archive path must be a regular non-symlink file.",
      false
    );
  }
  if (archiveStat.size < 4 || archiveStat.size > MAX_ARCHIVE_COMPRESSED_BYTES) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario archive size is outside valid ZIP bounds.",
      false
    );
  }

  let bytes: Buffer;
  try {
    bytes = await fs.promises.readFile(normalizedArchivePath);
  } catch {
    return errorResult("SCENARIO_ARCHIVE_ERROR", "Failed to read scenario archive file.", false);
  }
  if (!hasZipLocalFileSignature(bytes)) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario archive does not begin with a valid ZIP local header (PK\\x03\\x04).",
      false
    );
  }
  return okResult(bytes);
}

/** Coalesces concurrent on-the-fly directory packs, caching valid bytes and clearing in-flight promises. */
async function resolveOrPackScenarioDirectory(
  scenarioDir: string,
  state: ScenarioEndpointState
): Promise<OrchestratorResult<Buffer>> {
  if (state.cachedPackedBytes !== null) {
    return okResult(state.cachedPackedBytes);
  }
  if (state.inFlightPackPromise === null) {
    const packPromise = packScenarioDirToOpenHexBytes(scenarioDir);
    state.inFlightPackPromise = packPromise;
    packPromise.then(
      (result) => {
        if (result.ok) {
          state.cachedPackedBytes = Buffer.from(result.value);
        }
        if (state.inFlightPackPromise === packPromise) {
          state.inFlightPackPromise = null;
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
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Failed packing scenario directory into .openhex archive.",
      false
    );
  }
  if (!packedResult.ok) {
    return packedResult;
  }
  return okResult(Buffer.from(packedResult.value));
}

/** Handles `GET`/`HEAD /api/scenario.openhex` for both archive mode and coalesced directory mode. */
async function handleScenarioEndpoint(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  state: ScenarioEndpointState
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
    const packedResult = await resolveOrPackScenarioDirectory(state.scenarioDir, state);
    if (!packedResult.ok) {
      writeJsonStatus(response, 500, { error: packedResult.error });
      return;
    }
    archiveBuffer = packedResult.value;
  } else {
    writeJsonStatus(response, 404, {
      error: createOrchestratorError("SCENARIO_ARCHIVE_ERROR", "No scenario configured.", false)
    });
    return;
  }

  if (response.writableEnded || response.destroyed) {
    return;
  }
  response.writeHead(200, {
    "Content-Type": "application/octet-stream",
    "Content-Length": archiveBuffer.length,
    "X-Content-Type-Options": "nosniff"
  });
  if (request.method === "HEAD") {
    response.end();
  } else {
    response.end(archiveBuffer);
  }
}

/** Reports whether a candidate URL or decoded pathname contains forbidden static path tokens. */
function hasForbiddenStaticPathToken(candidatePath: string): boolean {
  return (
    candidatePath.includes("\0") ||
    candidatePath.includes("\\") ||
    candidatePath.includes("?") ||
    candidatePath.includes("#") ||
    candidatePath.startsWith("//") ||
    candidatePath.split("/").includes("..")
  );
}

/** Validates and decodes an incoming static asset request URL before dot-segment normalization. */
function validateAndDecodeStaticPathname(rawUrl: string): string | null {
  if (!rawUrl.startsWith("/") || hasForbiddenStaticPathToken(rawUrl)) {
    return null;
  }
  let decodedRawUrl: string;
  try {
    decodedRawUrl = decodeURIComponent(rawUrl);
  } catch {
    return null;
  }
  if (hasForbiddenStaticPathToken(decodedRawUrl)) {
    return null;
  }

  let parsedUrl: URL;
  try {
    parsedUrl = new URL(rawUrl, "http://127.0.0.1");
  } catch {
    return null;
  }
  let decodedPathname: string;
  try {
    decodedPathname = decodeURIComponent(parsedUrl.pathname);
  } catch {
    return null;
  }
  if (hasForbiddenStaticPathToken(decodedPathname)) {
    return null;
  }
  return decodedPathname === "/" ? "/index.html" : decodedPathname;
}

/** Resolves a validated pathname inside `webDistDir` verifying canonical containment and regular-file status. */
function resolveContainedStaticFile(
  webDistDir: string,
  mappedPathname: string
):
  | { readonly ok: true; readonly filePath: string }
  | { readonly ok: false; readonly statusCode: number; readonly message: string } {
  if (!fs.existsSync(webDistDir)) {
    return { ok: false, statusCode: 404, message: "Static UI assets are not available." };
  }
  let realRoot: string;
  try {
    realRoot = fs.realpathSync(webDistDir);
  } catch {
    return { ok: false, statusCode: 404, message: "Static UI root is unavailable." };
  }

  const candidatePath = path.join(realRoot, mappedPathname.replace(/^\/+/, ""));
  let realTarget: string;
  try {
    realTarget = fs.realpathSync(candidatePath);
  } catch (caughtError) {
    const errorCode = getErrnoCode(caughtError);
    if (errorCode === "ELOOP" || errorCode === "EACCES") {
      return { ok: false, statusCode: 403, message: "Access forbidden." };
    }
    return { ok: false, statusCode: 404, message: "Static asset not found." };
  }

  if (!isPathContainedWithinRoot(realRoot, realTarget, false)) {
    return { ok: false, statusCode: 403, message: "Static path escaped root directory." };
  }

  let fileStat: fs.Stats;
  try {
    fileStat = fs.statSync(realTarget);
  } catch {
    return { ok: false, statusCode: 404, message: "Static asset not found." };
  }
  if (!fileStat.isFile()) {
    return { ok: false, statusCode: 404, message: "Requested static path is not a file." };
  }
  return { ok: true, filePath: realTarget };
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

  const mappedPathname = validateAndDecodeStaticPathname(request.url ?? "/");
  if (mappedPathname === null) {
    writeJsonStatus(response, 400, {
      error: createOrchestratorError("INVALID_CONFIGURATION", "Forbidden or malformed static asset path.", false)
    });
    return;
  }

  const resolvedFile = resolveContainedStaticFile(webDistDir, mappedPathname);
  if (!resolvedFile.ok) {
    const errorCode = resolvedFile.statusCode === 403 ? "PROXY_ORIGIN_FORBIDDEN" : "STORAGE_IO_ERROR";
    writeJsonStatus(response, resolvedFile.statusCode, {
      error: createOrchestratorError(errorCode, resolvedFile.message, false)
    });
    return;
  }

  let fileBytes: Buffer;
  try {
    fileBytes = fs.readFileSync(resolvedFile.filePath);
  } catch {
    writeJsonStatus(response, 403, {
      error: createOrchestratorError("PROXY_ORIGIN_FORBIDDEN", "Unable to read static asset.", false)
    });
    return;
  }

  const extension = path.extname(resolvedFile.filePath).toLowerCase();
  const contentType = STATIC_MIME_TYPES[extension] ?? "application/octet-stream";
  response.writeHead(200, {
    "Content-Type": contentType,
    "Content-Length": fileBytes.length,
    "X-Content-Type-Options": "nosniff"
  });
  if (request.method === "HEAD") {
    response.end();
  } else {
    response.end(fileBytes);
  }
}

/** Creates the main HTTP request dispatcher enforcing uniform `127.0.0.1:<port>` `Host` checks. */
function createLauncherRequestListener(
  validated: ValidatedLauncherOptions,
  scenarioState: ScenarioEndpointState,
  shutdownSignal: AbortSignal,
  getBoundPort: () => number
): http.RequestListener {
  return (request, response) => {
    const boundPort = getBoundPort();
    const expectedHost = `${DEFAULT_LAUNCHER_HOST}:${boundPort}`;
    const rawUrl = request.url ?? "/";

    if (request.headers.host !== expectedHost) {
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
        shutdownSignal
      });
      return;
    }

    if (rawUrl === "/api/scenario.openhex") {
      void handleScenarioEndpoint(request, response, scenarioState);
      return;
    }

    handleStaticAssetRequest(request, response, validated.webDistDir);
  };
}

/** Binds `server` strictly on `127.0.0.1:<port>` mapping `EADDRINUSE` to `LAUNCHER_BIND_FAILED`. */
function bindHttpServerOnLoopback(
  server: http.Server,
  port: number
): Promise<OrchestratorResult<number>> {
  return new Promise<OrchestratorResult<number>>((resolve) => {
    const onError = (caughtError: NodeJS.ErrnoException): void => {
      server.off("listening", onListening);
      const errorCode = caughtError.code ?? "";
      resolve(
        errorResult(
          "LAUNCHER_BIND_FAILED",
          errorCode === "EADDRINUSE"
            ? `Port ${port} is already in use on ${DEFAULT_LAUNCHER_HOST}.`
            : `Failed to bind local launcher on ${DEFAULT_LAUNCHER_HOST}:${port}.`,
          false
        )
      );
    };
    const onListening = (): void => {
      server.off("error", onError);
      const address = server.address();
      const resolvedPort = address && typeof address !== "string" ? address.port : port;
      resolve(okResult(resolvedPort));
    };
    server.once("error", onError);
    server.once("listening", onListening);
    server.listen(port, DEFAULT_LAUNCHER_HOST);
  });
}

/** Wraps a bound launcher server in an idempotent `LocalLauncherHandle` with graceful drain. */
function createLauncherHandle(
  server: http.Server,
  boundPort: number,
  shutdownController: AbortController
): LocalLauncherHandle {
  let closePromise: Promise<void> | null = null;
  return {
    url: `http://${DEFAULT_LAUNCHER_HOST}:${boundPort}`,
    port: boundPort,
    /** Aborts in-flight proxy requests, drains idle connections, and closes the HTTP server. */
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
  const scenarioState: ScenarioEndpointState = {
    scenarioDir: validated.scenarioDir,
    scenarioArchivePath: validated.scenarioArchivePath,
    inFlightPackPromise: null,
    cachedPackedBytes: null
  };

  let boundPort = validated.port;
  const server = http.createServer(
    createLauncherRequestListener(validated, scenarioState, shutdownController.signal, () => boundPort)
  );

  // Deterministic Node 22 HTTP timeout ordering (RSK-138).
  server.keepAliveTimeout = 5_000;
  server.headersTimeout = 10_000;
  server.requestTimeout = validated.callTimeoutMs + 10_000;

  const bindResult = await bindHttpServerOnLoopback(server, validated.port);
  if (!bindResult.ok) {
    return bindResult;
  }
  boundPort = bindResult.value;
  return okResult(createLauncherHandle(server, boundPort, shutdownController));
}
