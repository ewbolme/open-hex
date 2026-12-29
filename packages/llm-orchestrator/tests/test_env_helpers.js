/**
 * Shared OS, network, CLI capture, and secret-canary assertion helpers used across
 * multiple `@open-hex/llm-orchestrator` test files.
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { runCli } from "../dist/node/index.js";

const TESTS_DIRECTORY = path.dirname(fileURLToPath(import.meta.url));
const PACKAGE_ROOT = path.resolve(TESTS_DIRECTORY, "..");

const WORKSPACE_ROOT = path.resolve(PACKAGE_ROOT, "..", "..");

/** Allocates a temporary directory under the OS temp folder with an idempotent cleanup hook. */
export function createTemporaryDirectory(label) {
  const directoryPath = fs.mkdtempSync(path.join(os.tmpdir(), `open-hex-orch-${label}-`));
  return {
    directoryPath,
    cleanup() {
      fs.rmSync(directoryPath, { recursive: true, force: true });
    }
  };
}

/** Creates a directory link (junction on Windows, symlink on POSIX); returns false on EPERM/EACCES. */
export function tryCreateDirectoryLink(targetPath, linkPath) {
  try {
    fs.symlinkSync(targetPath, linkPath, process.platform === "win32" ? "junction" : "dir");
    return true;
  } catch (caughtError) {
    if (caughtError && (caughtError.code === "EPERM" || caughtError.code === "EACCES")) {
      return false;
    }
    throw caughtError;
  }
}

/** Reserves and releases an ephemeral loopback TCP port in `1024..=65535`. */
export function allocateLoopbackPort() {
  return new Promise((resolve, reject) => {
    const probeServer = net.createServer();
    probeServer.unref();
    probeServer.once("error", reject);
    probeServer.listen(0, "127.0.0.1", () => {
      const address = probeServer.address();
      if (!address || typeof address === "string") {
        probeServer.close(() => reject(new Error("Failed to allocate numeric loopback port")));
        return;
      }
      const allocatedPort = address.port;
      probeServer.close((closeError) => {
        if (closeError) {
          reject(closeError);
          return;
        }
        resolve(allocatedPort);
      });
    });
  });
}

/** Sends a raw HTTP/1.1 request over `127.0.0.1` preserving exact Host, Origin, path, and headers. */
export function sendRawHttpRequest(port, options) {
  return new Promise((resolve, reject) => {
    const request = http.request(
      {
        host: "127.0.0.1",
        port,
        method: options.method ?? "GET",
        path: options.path ?? "/",
        headers: options.headers ?? {}
      },
      (response) => {
        const chunks = [];
        response.on("data", (chunk) => chunks.push(chunk));
        response.on("end", () => {
          const bodyBuffer = Buffer.concat(chunks);
          resolve({
            status: response.statusCode ?? 0,
            headers: response.headers,
            bodyBuffer,
            bodyText: bodyBuffer.toString("utf8")
          });
        });
      }
    );
    request.on("error", reject);
    if (options.body !== undefined) {
      request.write(options.body);
    }
    request.end();
  });
}

/** Locates the compiled `open-hex-stdio-host` binary in workspace `target/release` or `target/debug`. */
export function resolveBuiltStdioHostBinary() {
  const executableSuffix = process.platform === "win32" ? ".exe" : "";
  const candidatePaths = [
    path.join(WORKSPACE_ROOT, "target", "release", `open-hex-stdio-host${executableSuffix}`),
    path.join(WORKSPACE_ROOT, "target", "debug", `open-hex-stdio-host${executableSuffix}`)
  ];
  for (const candidatePath of candidatePaths) {
    if (fs.existsSync(candidatePath)) {
      return candidatePath;
    }
  }
  throw new Error(`Missing open-hex-stdio-host binary; checked: ${candidatePaths.join(", ")}`);
}

/** Executes `runCli` capturing stdout and stderr lines with an optional `onStdoutLine` observer. */
export async function invokeCapturedCli(argumentsList, options = {}) {
  const stdoutLines = [];
  const stderrLines = [];
  const exitCode = await runCli(argumentsList, {
    stdout(line) {
      stdoutLines.push(line);
      if (typeof options.onStdoutLine === "function") {
        options.onStdoutLine(line);
      }
    },
    stderr(line) {
      stderrLines.push(line);
    },
    env: options.env ?? {},
    cwd: options.cwd,
    signal: options.signal
  });
  return {
    exitCode,
    stdoutText: stdoutLines.join("\n"),
    stderrText: stderrLines.join("\n"),
    stdoutLines,
    stderrLines
  };
}

/** Asserts that none of the forbidden canary substrings appear in `text`. */
export function assertNoSecretLeaked(label, text, forbiddenCanaries) {
  for (const canary of forbiddenCanaries) {
    assert.equal(text.includes(canary), false, `Expected zero leakage of "${canary}" in ${label}`);
  }
}
