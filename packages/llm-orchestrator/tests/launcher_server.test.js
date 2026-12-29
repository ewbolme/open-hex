/**
 * Offline unit and loopback integration tests for `startLocalLauncherServer`
 * binding, option validation, static asset containment, and archive-mode serving
 * (`design.md` §2.3.3; covers `G-4`, `INV-6`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import { MAX_CALL_TIMEOUT_MS } from "../dist/browser/index.js";
import {
  packScenarioDirToOpenHexBytes,
  startLocalLauncherServer
} from "../dist/node/index.js";
import { writeMinimalLandScenarioDirectory } from "./scenario_fixtures.js";
import {
  allocateLoopbackPort,
  assertNoSecretLeaked,
  createTemporaryDirectory,
  sendRawHttpRequest,
  tryCreateDirectoryLink
} from "./test_env_helpers.js";

const WEB_CLIENT_INDEX_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../../packages/web-client/dist/index.html"
);

/** G-4 & INV-6: deterministic loopback binding, option validation, and EADDRINUSE handling. */
describe("startLocalLauncherServer binding and option validation (G-4, INV-6)", () => {
  /** Verifies invalid host, port, timeout, byte caps, and conflicting or missing explicit paths fail closed. */
  test("rejects invalid host, port, timeout, byte cap, and conflicting or missing explicit path options", async () => {
    const temporary = createTemporaryDirectory("launcher-invalid");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const archivePath = path.join(temporary.directoryPath, "pack.openhex");
      fs.writeFileSync(archivePath, Buffer.from("PK\x03\x04dummy"));
      const missingPath = path.join(temporary.directoryPath, "does_not_exist");

      const invalidCases = [
        { label: "non-loopback host 0.0.0.0", options: { host: "0.0.0.0", port: 41731 } },
        { label: "localhost alias", options: { host: "localhost", port: 41731 } },
        { label: "port below 1024", options: { port: 80 } },
        { label: "port above 65535", options: { port: 70000 } },
        { label: "callTimeoutMs above ceiling", options: { callTimeoutMs: MAX_CALL_TIMEOUT_MS + 1 } },
        { label: "non-positive proxyMaxRequestBytes", options: { proxyMaxRequestBytes: 0 } },
        { label: "mutually exclusive scenario sources", options: { scenarioDir: scenarioDirectory, scenarioArchivePath: archivePath } },
        { label: "missing explicit webDistDir", options: { webDistDir: missingPath } },
        { label: "missing explicit scenarioDir", options: { scenarioDir: missingPath } },
        { label: "missing explicit scenarioArchivePath", options: { scenarioArchivePath: missingPath } }
      ];
      for (const optionCase of invalidCases) {
        const launchResult = await startLocalLauncherServer(optionCase.options);
        assert.equal(launchResult.ok, false, optionCase.label);
        assert.equal(launchResult.error.code, "INVALID_CONFIGURATION", optionCase.label);
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies EADDRINUSE port conflict fails fast with LAUNCHER_BIND_FAILED. */
  test("fails fast with LAUNCHER_BIND_FAILED when the target port is already occupied", async () => {
    const port = await allocateLoopbackPort();
    const blockerServer = http.createServer((_request, response) => response.end("occupied"));
    await new Promise((resolve) => blockerServer.listen(port, "127.0.0.1", resolve));
    try {
      const conflictResult = await startLocalLauncherServer({ port });
      assert.equal(conflictResult.ok, false);
      assert.equal(conflictResult.error.code, "LAUNCHER_BIND_FAILED");
    } finally {
      await new Promise((resolve) => blockerServer.close(resolve));
    }
  });

  /** Verifies omitted default webDistDir follows workspace state and an empty webDistDir deterministically returns 404. */
  test("binds on 127.0.0.1 ephemeral port and returns 404 cleanly when static index.html is absent", async () => {
    const freePort = await allocateLoopbackPort();
    const defaultLauncher = await startLocalLauncherServer({ port: freePort });
    assert.equal(defaultLauncher.ok, true);
    try {
      assert.equal(defaultLauncher.value.port, freePort);
      assert.equal(defaultLauncher.value.url, `http://127.0.0.1:${freePort}`);
      const expectedDefaultStatus = fs.existsSync(WEB_CLIENT_INDEX_PATH) ? 200 : 404;
      const defaultResponse = await sendRawHttpRequest(freePort, {
        path: "/",
        headers: { Host: `127.0.0.1:${freePort}` }
      });
      assert.equal(defaultResponse.status, expectedDefaultStatus);
    } finally {
      await defaultLauncher.value.close();
    }

    const temporary = createTemporaryDirectory("launcher-empty-web");
    const emptyPort = await allocateLoopbackPort();
    const emptyLauncher = await startLocalLauncherServer({
      port: emptyPort,
      webDistDir: temporary.directoryPath
    });
    assert.equal(emptyLauncher.ok, true);
    try {
      const missingIndexResponse = await sendRawHttpRequest(emptyPort, {
        path: "/",
        headers: { Host: `127.0.0.1:${emptyPort}` }
      });
      assert.equal(missingIndexResponse.status, 404);
    } finally {
      await emptyLauncher.value.close();
      temporary.cleanup();
    }
  });
});

/** G-4 & INV-6: static asset serving, canonical containment, and scenarioArchivePath mode. */
describe("Static asset containment and scenarioArchivePath endpoint (G-4, INV-6)", () => {
  /** Verifies static index.html, application/wasm MIME, HEAD, 405, and mismatched Host 403 handling. */
  test("serves index.html and application/wasm, supports HEAD, rejects POST 405 and mismatched Host 403", async () => {
    const temporary = createTemporaryDirectory("launcher-static-ok");
    const webDirectory = path.join(temporary.directoryPath, "web");
    fs.mkdirSync(webDirectory, { recursive: true });
    fs.writeFileSync(path.join(webDirectory, "index.html"), "<html>ok</html>", "utf8");
    fs.writeFileSync(path.join(webDirectory, "engine.wasm"), Buffer.from([0x00, 0x61, 0x73, 0x6d]));

    const port = await allocateLoopbackPort();
    const launcher = await startLocalLauncherServer({ port, webDistDir: webDirectory });
    assert.equal(launcher.ok, true);
    try {
      const validHost = { Host: `127.0.0.1:${port}` };
      const indexResponse = await sendRawHttpRequest(port, { path: "/", headers: validHost });
      assert.equal(indexResponse.status, 200);
      assert.equal(indexResponse.bodyText, "<html>ok</html>");

      const wasmResponse = await sendRawHttpRequest(port, { path: "/engine.wasm", headers: validHost });
      assert.equal(wasmResponse.status, 200);
      assert.equal(wasmResponse.headers["content-type"], "application/wasm");

      const headResponse = await sendRawHttpRequest(port, { method: "HEAD", path: "/engine.wasm", headers: validHost });
      assert.equal(headResponse.status, 200);
      assert.equal(headResponse.bodyBuffer.length, 0);

      const postResponse = await sendRawHttpRequest(port, { method: "POST", path: "/index.html", headers: validHost });
      assert.equal(postResponse.status, 405);

      const badHostResponse = await sendRawHttpRequest(port, { path: "/", headers: { Host: "evil.example:41731" } });
      assert.equal(badHostResponse.status, 403);
      assert.equal(JSON.parse(badHostResponse.bodyText).error.code, "PROXY_ORIGIN_FORBIDDEN");
    } finally {
      await launcher.value.close();
      temporary.cleanup();
    }
  });

  /** Verifies static path validation blocks protocol-relative URLs, queries, traversal, symlinks, and directories. */
  test("blocks protocol-relative paths, queries, malformed encoding, traversal, symlink escapes, and directory targets", async () => {
    const temporary = createTemporaryDirectory("launcher-static-escape");
    const webDirectory = path.join(temporary.directoryPath, "web");
    const outsideDirectory = path.join(temporary.directoryPath, "outside");
    fs.mkdirSync(path.join(webDirectory, "subdir"), { recursive: true });
    fs.mkdirSync(outsideDirectory, { recursive: true });
    fs.writeFileSync(path.join(outsideDirectory, "secret.txt"), "OUTSIDE_SECRET", "utf8");
    const createdSymlink = tryCreateDirectoryLink(outsideDirectory, path.join(webDirectory, "escape_link"));

    const port = await allocateLoopbackPort();
    const launcher = await startLocalLauncherServer({ port, webDistDir: webDirectory });
    assert.equal(launcher.ok, true);
    try {
      const validHost = { Host: `127.0.0.1:${port}` };
      const rejectedPaths = [
        { label: "protocol-relative path", path: "//evil.example/index.html", expected: [400] },
        { label: "unexpected query string", path: "/index.html?x=1", expected: [400] },
        { label: "malformed percent encoding", path: "/%E0%A4%A", expected: [400] },
        { label: "encoded parent traversal", path: "/%2e%2e/outside/secret.txt", expected: [400, 403] },
        ...(createdSymlink ? [{ label: "symlink escape", path: "/escape_link/secret.txt", expected: [403] }] : []),
        { label: "missing asset", path: "/missing.js", expected: [404] },
        { label: "directory target", path: "/subdir", expected: [404] }
      ];
      for (const pathCase of rejectedPaths) {
        const response = await sendRawHttpRequest(port, { path: pathCase.path, headers: validHost });
        assert.equal(pathCase.expected.includes(response.status), true, `${pathCase.label}: HTTP ${response.status}`);
        assertNoSecretLeaked(pathCase.label, response.bodyText, ["OUTSIDE_SECRET"]);
      }
    } finally {
      await launcher.value.close();
      temporary.cleanup();
    }
  });

  /** Verifies scenarioArchivePath serves valid .openhex archives over GET/HEAD, rejects POST 405, and rejects non-ZIP files. */
  test("serves valid scenarioArchivePath archives cleanly and fails closed on corrupt non-ZIP archives", async () => {
    const temporary = createTemporaryDirectory("launcher-archive");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const packed = await packScenarioDirToOpenHexBytes(scenarioDirectory);
      assert.equal(packed.ok, true);
      const validArchivePath = path.join(temporary.directoryPath, "valid.openhex");
      fs.writeFileSync(validArchivePath, packed.value);

      const port = await allocateLoopbackPort();
      const launcher = await startLocalLauncherServer({ port, scenarioArchivePath: validArchivePath });
      assert.equal(launcher.ok, true);
      try {
        const validHost = { Host: `127.0.0.1:${port}` };
        const getResponse = await sendRawHttpRequest(port, { path: "/api/scenario.openhex", headers: validHost });
        assert.equal(getResponse.status, 200);
        assert.equal(getResponse.headers["content-type"], "application/octet-stream");
        assert.deepEqual(getResponse.bodyBuffer, Buffer.from(packed.value));

        const headResponse = await sendRawHttpRequest(port, { method: "HEAD", path: "/api/scenario.openhex", headers: validHost });
        assert.equal(headResponse.status, 200);
        assert.equal(headResponse.bodyBuffer.length, 0);

        const postResponse = await sendRawHttpRequest(port, { method: "POST", path: "/api/scenario.openhex", headers: validHost });
        assert.equal(postResponse.status, 405);
      } finally {
        await launcher.value.close();
      }

      const corruptArchivePath = path.join(temporary.directoryPath, "corrupt.openhex");
      fs.writeFileSync(corruptArchivePath, Buffer.from("NOT_A_ZIP_HEADER"));
      const corruptPort = await allocateLoopbackPort();
      const corruptLauncher = await startLocalLauncherServer({ port: corruptPort, scenarioArchivePath: corruptArchivePath });
      if (corruptLauncher.ok) {
        try {
          const corruptResponse = await sendRawHttpRequest(corruptPort, {
            path: "/api/scenario.openhex",
            headers: { Host: `127.0.0.1:${corruptPort}` }
          });
          assert.ok(corruptResponse.status >= 400);
        } finally {
          await corruptLauncher.value.close();
        }
      } else {
        assert.ok(["INVALID_CONFIGURATION", "SCENARIO_ARCHIVE_ERROR"].includes(corruptLauncher.error.code));
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** Code Critic regressions: valid ..-prefixed static assets and X-Content-Type-Options: nosniff header. */
describe("Launcher server Code Critic regressions (CODE-050, CODE-089)", () => {
  /** CODE-050: Verifies valid in-root ..bundle.js serves with 200 while parent traversal stays blocked. */
  test("serves valid in-root ..-prefixed static assets while still blocking parent directory traversal", async () => {
    const temporary = createTemporaryDirectory("launcher-code050");
    const webDirectory = path.join(temporary.directoryPath, "web");
    fs.mkdirSync(webDirectory, { recursive: true });
    fs.writeFileSync(path.join(webDirectory, "..bundle.js"), "export const ok = true;\n", "utf8");
    fs.writeFileSync(path.join(temporary.directoryPath, "outside.txt"), "OUTSIDE", "utf8");

    const port = await allocateLoopbackPort();
    const launcher = await startLocalLauncherServer({ port, webDistDir: webDirectory });
    assert.equal(launcher.ok, true);
    try {
      const validHost = { Host: `127.0.0.1:${port}` };
      const dotPrefixResponse = await sendRawHttpRequest(port, { path: "/..bundle.js", headers: validHost });
      assert.equal(dotPrefixResponse.status, 200);
      assert.equal(dotPrefixResponse.bodyText, "export const ok = true;\n");

      const escapeResponse = await sendRawHttpRequest(port, { path: "/%2e%2e/outside.txt", headers: validHost });
      assert.equal([400, 403].includes(escapeResponse.status), true);
    } finally {
      await launcher.value.close();
      temporary.cleanup();
    }
  });

  /** CODE-089: Verifies X-Content-Type-Options: nosniff is emitted on static, /api/scenario.openhex, and error responses. */
  test("emits X-Content-Type-Options: nosniff on static assets, /api/scenario.openhex, and JSON error responses", async () => {
    const temporary = createTemporaryDirectory("launcher-code089");
    const webDirectory = path.join(temporary.directoryPath, "web");
    const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
    fs.mkdirSync(webDirectory, { recursive: true });
    fs.writeFileSync(path.join(webDirectory, "index.html"), "<html>ok</html>", "utf8");

    const port = await allocateLoopbackPort();
    const launcher = await startLocalLauncherServer({
      port,
      webDistDir: webDirectory,
      scenarioDir: scenarioDirectory
    });
    assert.equal(launcher.ok, true);
    try {
      const validHost = { Host: `127.0.0.1:${port}` };
      const staticResponse = await sendRawHttpRequest(port, { path: "/", headers: validHost });
      assert.equal(staticResponse.status, 200);
      assert.equal(staticResponse.headers["x-content-type-options"], "nosniff");

      const scenarioResponse = await sendRawHttpRequest(port, { path: "/api/scenario.openhex", headers: validHost });
      assert.equal(scenarioResponse.status, 200);
      assert.equal(scenarioResponse.headers["x-content-type-options"], "nosniff");

      const missingErrorResponse = await sendRawHttpRequest(port, { path: "/missing.js", headers: validHost });
      assert.equal(missingErrorResponse.status, 404);
      assert.equal(missingErrorResponse.headers["x-content-type-options"], "nosniff");
    } finally {
      await launcher.value.close();
      temporary.cleanup();
    }
  });
});
