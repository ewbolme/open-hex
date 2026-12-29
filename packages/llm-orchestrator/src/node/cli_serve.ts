/**
 * Command handler for `open-hex-cli serve` binding the deterministic `127.0.0.1`
 * local launcher server and draining connections cleanly on `AbortSignal`
 * (`design.md` §2.3.5; covers `G-4`, `G-6`, `INV-6`).
 */

import fs from "node:fs";
import {
  DEFAULT_LAUNCHER_HOST,
  DEFAULT_LAUNCHER_PORT,
  type LocalLauncherConfig,
  MAX_CALL_TIMEOUT_MS,
  type OrchestratorResult
} from "@open-hex/llm-orchestrator";
import { errorResult, okResult } from "../../dist/browser/shared_helpers.js";
import { loadLocalLauncherConfigFile } from "./cli_config.js";
import { type ResolvedCliIo, emitErrorAndExitCode } from "./cli_formatters.js";
import { parseStrictIntegerFlag, resolveCliPath } from "./cli_runtime.js";
import { startLocalLauncherServer } from "./launcher_server.js";
import {
  resolveDefaultScenarioDirectory,
  resolveDefaultWebDistDirectory
} from "./workspace_paths.js";

/** Parsed options for `open-hex-cli serve`. */
export interface ServeCommandOptions {
  readonly port?: string;
  readonly webDist?: string;
  readonly scenarioDir?: string;
  readonly scenarioArchive?: string;
  readonly config?: string;
  readonly callTimeoutMs?: string;
}

/** Validated options resolved by merging `--config` with explicit CLI flag overrides. */
interface ResolvedServeInputs {
  readonly port: number;
  readonly callTimeoutMs: number | undefined;
  readonly webDistDir: string | undefined;
  readonly scenarioDir: string | undefined;
  readonly scenarioArchivePath: string | undefined;
  readonly proxyMaxRequestBytes: number | undefined;
  readonly proxyMaxResponseBytes: number | undefined;
}

/** Validates `--config`, `--port`, `--call-timeout-ms`, and scenario/web path flags for `serve`. */
function resolveServeInputs(
  options: ServeCommandOptions,
  io: ResolvedCliIo
): OrchestratorResult<ResolvedServeInputs> {
  if (options.scenarioDir && options.scenarioArchive) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "serve accepts either --scenario-dir or --scenario-archive, not both.",
      false
    );
  }

  let fileConfig: LocalLauncherConfig = { config_version: "1.0" };
  if (options.config) {
    const configResult = loadLocalLauncherConfigFile(resolveCliPath(io.cwd, options.config));
    if (!configResult.ok) {
      return configResult;
    }
    fileConfig = configResult.value;
  }

  let port = fileConfig.port ?? DEFAULT_LAUNCHER_PORT;
  if (options.port !== undefined) {
    const portResult = parseStrictIntegerFlag(options.port, "--port", 1024, 65535);
    if (!portResult.ok) {
      return portResult;
    }
    port = portResult.value;
  }

  let callTimeoutMs = fileConfig.callTimeoutMs;
  if (options.callTimeoutMs !== undefined) {
    const timeoutResult = parseStrictIntegerFlag(
      options.callTimeoutMs,
      "--call-timeout-ms",
      1,
      MAX_CALL_TIMEOUT_MS
    );
    if (!timeoutResult.ok) {
      return timeoutResult;
    }
    callTimeoutMs = timeoutResult.value;
  }

  return okResult({
    port,
    callTimeoutMs,
    webDistDir: options.webDist ? resolveCliPath(io.cwd, options.webDist) : undefined,
    scenarioDir: options.scenarioDir ? resolveCliPath(io.cwd, options.scenarioDir) : undefined,
    scenarioArchivePath: options.scenarioArchive
      ? resolveCliPath(io.cwd, options.scenarioArchive)
      : undefined,
    proxyMaxRequestBytes: fileConfig.proxyMaxRequestBytes,
    proxyMaxResponseBytes: fileConfig.proxyMaxResponseBytes
  });
}

/**
 * Executes `open-hex-cli serve`, starting the `127.0.0.1` local launcher server, printing
 * the bound URL and asset status, waiting until `io.signal` aborts, and closing the server
 * cleanly inside an immediately-entered `try/finally` block (`design.md` §2.3.5).
 *
 * @param options - Parsed `serve` subcommand flags (`--port`, `--web-dist`, `--scenario-dir`, `--scenario-archive`, `--config`, `--call-timeout-ms`).
 * @param io - Resolved CLI stdout/stderr/env/cwd/signal hooks.
 * @returns Exit code `0` on clean signal shutdown, `4` on `EADDRINUSE`, or `2` on invalid flags/config/paths.
 */
export async function executeServeCommand(
  options: ServeCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  const inputsResult = resolveServeInputs(options, io);
  if (!inputsResult.ok) {
    return emitErrorAndExitCode(io, inputsResult.error);
  }
  const inputs = inputsResult.value;

  const launcherResult = await startLocalLauncherServer({
    host: DEFAULT_LAUNCHER_HOST,
    port: inputs.port,
    webDistDir: inputs.webDistDir,
    scenarioDir: inputs.scenarioDir,
    scenarioArchivePath: inputs.scenarioArchivePath,
    callTimeoutMs: inputs.callTimeoutMs,
    proxyMaxRequestBytes: inputs.proxyMaxRequestBytes,
    proxyMaxResponseBytes: inputs.proxyMaxResponseBytes
  });
  if (!launcherResult.ok) {
    return emitErrorAndExitCode(io, launcherResult.error);
  }
  const handle = launcherResult.value;
  const externalSignal = io.signal;
  let stopWait: () => void = () => {};

  try {
    const effectiveWebDist = inputs.webDistDir ?? resolveDefaultWebDistDirectory();
    const uiStatusText = fs.existsSync(effectiveWebDist)
      ? `UI assets: ${effectiveWebDist}`
      : "UI assets not found — API/scenario mode only";
    const scenarioLabel =
      inputs.scenarioArchivePath ?? inputs.scenarioDir ?? resolveDefaultScenarioDirectory();

    const waitUntilAborted = new Promise<void>((resolve) => {
      stopWait = resolve;
    });

    if (externalSignal) {
      if (externalSignal.aborted) {
        stopWait();
      } else {
        externalSignal.addEventListener("abort", stopWait, { once: true });
      }
    }

    // Emit bound URL after registering abort listener so synchronous observers abort cleanly.
    io.stdout(
      `Serving ${handle.url} (scenario: ${scenarioLabel}; ${uiStatusText}); Ctrl-C to stop`
    );

    if (externalSignal?.aborted) {
      stopWait();
    }

    await waitUntilAborted;
    return 0;
  } finally {
    if (externalSignal) {
      externalSignal.removeEventListener("abort", stopWait);
    }
    await handle.close();
  }
}
