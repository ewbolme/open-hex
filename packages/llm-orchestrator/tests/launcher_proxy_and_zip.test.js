/**
 * Offline unit and loopback integration tests for `startLocalLauncherServer`,
 * same-origin `POST /api/llm/proxy`, static asset containment, and
 * `packScenarioDirToOpenHexBytes` / `GET /api/scenario.openhex`
 * (`design.md` §2.3.3; covers `G-4`, `INV-2`, `INV-6`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { describe, test } from "node:test";
import { MAX_CALL_TIMEOUT_MS } from "../dist/browser/index.js";
import {
  createStdioEngineTransport,
  packScenarioDirToOpenHexBytes,
  startLocalLauncherServer
} from "../dist/node/index.js";
import {
  DEFAULT_MATCH_SEED,
  allocateLoopbackPort,
  assertNoSecretLeaked,
  createCorrelationContext,
  createTemporaryDirectory,
  resolveBuiltStdioHostBinary,
  tryCreateDirectoryLink,
  writeMinimalLandScenarioDirectory
} from "./fixtures.js";

/** Sends a raw HTTP/1.1 request over `127.0.0.1` preserving exact Host/Origin/path/headers. */
function sendRawHttpRequest(port, options) {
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

/** Builds the 6 correlation headers matching a `CorrelationContext` object. */
function buildCorrelationHeaders(correlation) {
  return {
    "X-OpenHex-Correlation-Match-Id": correlation.match_id,
    "X-OpenHex-Correlation-Turn-Seq": String(correlation.turn_seq),
    "X-OpenHex-Correlation-Major-Power-Id": correlation.major_power_id,
    "X-OpenHex-Correlation-Stage-Id": correlation.stage_id,
    "X-OpenHex-Correlation-Role-Id": correlation.role_id,
    "X-OpenHex-Correlation-Attempt": String(correlation.attempt)
  };
}

/** Parses local file header entries from a standard ZIP buffer to verify path order and UTF-8 flags. */
function parseZipLocalEntries(zipBytes) {
  const entries = [];
  const buffer = Buffer.from(zipBytes);
  let offset = 0;
  while (offset + 30 <= buffer.length && buffer.readUInt32LE(offset) === 0x04034b50) {
    const flags = buffer.readUInt16LE(offset + 6);
    const compressedSize = buffer.readUInt32LE(offset + 18);
    const fileNameLength = buffer.readUInt16LE(offset + 26);
    const extraLength = buffer.readUInt16LE(offset + 28);
    const nameStart = offset + 30;
    const name = buffer.subarray(nameStart, nameStart + fileNameLength).toString("utf8");
    entries.push({ name, flags });
    offset = nameStart + fileNameLength + extraLength + compressedSize;
  }
  return entries;
}

/** G-4 & INV-6: deterministic loopback binding, EADDRINUSE handling, and option validation. */
describe("startLocalLauncherServer binding and option validation (G-4, INV-6)", () => {
  test("rejects invalid host, port, timeout, byte cap, and conflicting or missing explicit path options", async () => {
    const temporary = createTemporaryDirectory("launcher-invalid");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const archivePath = path.join(temporary.directoryPath, "pack.openhex");
      fs.writeFileSync(archivePath, Buffer.from("PK\x03\x04dummy"));
      const missingPath = path.join(temporary.directoryPath, "does_not_exist");

      const invalidOptionCases = [
        { label: "non-loopback host 0.0.0.0", options: { host: "0.0.0.0", port: 41731 } },
        { label: "localhost alias rejected", options: { host: "localhost", port: 41731 } },
        { label: "privileged port below 1024", options: { port: 80 } },
        { label: "port above 65535", options: { port: 70000 } },
        { label: "callTimeoutMs above MAX_CALL_TIMEOUT_MS", options: { callTimeoutMs: MAX_CALL_TIMEOUT_MS + 1 } },
        { label: "non-positive proxyMaxRequestBytes", options: { proxyMaxRequestBytes: 0 } },
        {
          label: "mutually exclusive scenarioDir and scenarioArchivePath",
          options: { scenarioDir: scenarioDirectory, scenarioArchivePath: archivePath }
        },
        { label: "missing explicit webDistDir", options: { webDistDir: missingPath } },
        { label: "missing explicit scenarioDir", options: { scenarioDir: missingPath } },
        { label: "missing explicit scenarioArchivePath", options: { scenarioArchivePath: missingPath } }
      ];

      for (const optionCase of invalidOptionCases) {
        const launchResult = await startLocalLauncherServer(optionCase.options);
        assert.equal(launchResult.ok, false, optionCase.label);
        assert.equal(launchResult.error.code, "INVALID_CONFIGURATION", optionCase.label);
      }
    } finally {
      temporary.cleanup();
    }
  });

  test("binds on 127.0.0.1 ephemeral port, serves 404 on absent omitted defaults, and returns LAUNCHER_BIND_FAILED on EADDRINUSE", async () => {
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

    const freePort = await allocateLoopbackPort();
    const launchResult = await startLocalLauncherServer({ port: freePort });
    assert.equal(launchResult.ok, true);
    try {
      assert.equal(launchResult.value.port, freePort);
      assert.equal(launchResult.value.url, `http://127.0.0.1:${freePort}`);
      const rootResponse = await sendRawHttpRequest(freePort, {
        path: "/",
        headers: { Host: `127.0.0.1:${freePort}` }
      });
      assert.equal(rootResponse.status, 404);
    } finally {
      await launchResult.value.close();
    }
  });
});

/** G-4, INV-2 & INV-6: Host/Origin/Sec-Fetch-Site checks, proxy wire contract, byte caps, and abort draining. */
describe("POST /api/llm/proxy security, wire contract, byte caps, and abort semantics (G-4, INV-2, INV-6)", () => {
  test("rejects mismatched Host across all routes and invalid Origin, Sec-Fetch-Site, method, MIME, JSON, and correlation headers on proxy", async () => {
    const port = await allocateLoopbackPort();
    const launchResult = await startLocalLauncherServer({ port });
    assert.equal(launchResult.ok, true);

    try {
      const validOrigin = `http://127.0.0.1:${port}`;
      const validHost = `127.0.0.1:${port}`;
      const correlation = createCorrelationContext();
      const validBody = JSON.stringify({
        targetUrl: "https://api.openai.com/v1/chat/completions",
        headers: { Authorization: "Bearer secret" },
        body: { model: "gpt-4o" },
        correlation
      });

      const badHostResponse = await sendRawHttpRequest(port, {
        path: "/",
        headers: { Host: "evil.example:41731" }
      });
      assert.equal(badHostResponse.status, 403);
      assert.equal(JSON.parse(badHostResponse.bodyText).error.code, "PROXY_ORIGIN_FORBIDDEN");

      const rejectedProxyCases = [
        {
          label: "missing Origin header",
          method: "POST",
          headers: { Host: validHost, "Content-Type": "application/json", ...buildCorrelationHeaders(correlation) },
          body: validBody,
          expectedStatuses: [403]
        },
        {
          label: "null Origin header",
          method: "POST",
          headers: { Host: validHost, Origin: "null", "Content-Type": "application/json", ...buildCorrelationHeaders(correlation) },
          body: validBody,
          expectedStatuses: [403]
        },
        {
          label: "cross-site Sec-Fetch-Site",
          method: "POST",
          headers: {
            Host: validHost,
            Origin: validOrigin,
            "Sec-Fetch-Site": "cross-site",
            "Content-Type": "application/json",
            ...buildCorrelationHeaders(correlation)
          },
          body: validBody,
          expectedStatuses: [403]
        },
        {
          label: "GET method rejected with 405",
          method: "GET",
          headers: { Host: validHost, Origin: validOrigin },
          body: undefined,
          expectedStatuses: [405]
        },
        {
          label: "non-JSON Content-Type rejected",
          method: "POST",
          headers: { Host: validHost, Origin: validOrigin, "Content-Type": "text/plain", ...buildCorrelationHeaders(correlation) },
          body: validBody,
          expectedStatuses: [400, 403, 415]
        },
        {
          label: "malformed JSON emits static non-reflecting 400",
          method: "POST",
          headers: { Host: validHost, Origin: validOrigin, "Content-Type": "application/json", ...buildCorrelationHeaders(correlation) },
          body: "{CANARY_MALFORMED_SECRET",
          expectedStatuses: [400]
        },
        {
          label: "unknown key in ProxyLlmRequest rejected with 400",
          method: "POST",
          headers: { Host: validHost, Origin: validOrigin, "Content-Type": "application/json", ...buildCorrelationHeaders(correlation) },
          body: JSON.stringify({ ...JSON.parse(validBody), unexpectedKey: true }),
          expectedStatuses: [400]
        },
        {
          label: "correlation header mismatch rejected with 400",
          method: "POST",
          headers: {
            Host: validHost,
            Origin: validOrigin,
            "Content-Type": "application/json",
            ...buildCorrelationHeaders({ ...correlation, attempt: 99 })
          },
          body: validBody,
          expectedStatuses: [400]
        }
      ];

      for (const proxyCase of rejectedProxyCases) {
        const response = await sendRawHttpRequest(port, {
          method: proxyCase.method,
          path: "/api/llm/proxy",
          headers: proxyCase.headers,
          body: proxyCase.body
        });
        assert.equal(
          proxyCase.expectedStatuses.includes(response.status),
          true,
          `${proxyCase.label}: got HTTP ${response.status}`
        );
        assert.equal(response.headers["access-control-allow-origin"], undefined, proxyCase.label);
        assert.equal(response.headers["x-openhex-proxy-error"], "1", proxyCase.label);
        assertNoSecretLeaked(proxyCase.label, response.bodyText, ["CANARY_MALFORMED_SECRET"]);
      }
    } finally {
      await launchResult.value.close();
    }
  });

  test("forwards valid proxied calls stripping ambient headers, scrubs JSON leaves, blocks 3xx, and enforces chunked 413 and 502 byte caps", async () => {
    const port = await allocateLoopbackPort();
    const capturedUpstreamCalls = [];
    let upstreamMode = "ok";
    const canarySecret = "sk-proxy-canary-secret-12345";

    const launchResult = await startLocalLauncherServer({
      port,
      callTimeoutMs: 5_000,
      proxyMaxRequestBytes: 512,
      proxyMaxResponseBytes: 512,
      fetchFn: async (url, init) => {
        capturedUpstreamCalls.push({ url: String(url), init });
        if (upstreamMode === "redirect") {
          return new Response(null, {
            status: 302,
            headers: { location: `https://evil.example/?token=${canarySecret}` }
          });
        }
        if (upstreamMode === "oversized_response") {
          return new Response(JSON.stringify({ text: "x".repeat(1024) }), {
            status: 200,
            headers: { "content-type": "application/json" }
          });
        }
        return new Response(
          JSON.stringify({ message: `echo ${canarySecret} from https://secret-host.example/v1` }),
          {
            status: 200,
            headers: {
              "content-type": "application/json",
              "x-request-id": "req-abc",
              "set-cookie": "session=should-not-forward"
            }
          }
        );
      }
    });
    assert.equal(launchResult.ok, true);

    try {
      const correlation = createCorrelationContext();
      const baseHeaders = {
        Host: `127.0.0.1:${port}`,
        Origin: `http://127.0.0.1:${port}`,
        "Sec-Fetch-Site": "same-origin",
        "Content-Type": "application/json; charset=utf-8",
        ...buildCorrelationHeaders(correlation)
      };

      const validProxyPayload = JSON.stringify({
        targetUrl: "https://secret-host.example/v1/chat/completions",
        headers: {
          Authorization: `Bearer ${canarySecret}`,
          Host: "spoofed.example",
          Cookie: "secret=1",
          "X-OpenHex-Correlation-Match-Id": "strip-me"
        },
        body: { model: "gpt-4o" },
        correlation,
        timeoutMs: 999_999
      });

      const okResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: baseHeaders,
        body: validProxyPayload
      });
      assert.equal(okResponse.status, 200);
      assert.equal(capturedUpstreamCalls[0].init.method, "POST");
      assert.equal(capturedUpstreamCalls[0].init.redirect, "manual");
      const upstreamHeaders = new Headers(capturedUpstreamCalls[0].init.headers);
      assert.equal(upstreamHeaders.get("host"), null);
      assert.equal(upstreamHeaders.get("cookie"), null);
      assert.equal(upstreamHeaders.get("x-openhex-correlation-match-id"), null);
      assert.equal(upstreamHeaders.get("content-type"), "application/json");

      const parsedProxyEnvelope = JSON.parse(okResponse.bodyText);
      assert.equal(parsedProxyEnvelope.headers["x-request-id"], "req-abc");
      assert.equal(parsedProxyEnvelope.headers["set-cookie"], undefined);
      assertNoSecretLeaked("proxy 200 bodyText", parsedProxyEnvelope.bodyText, [
        canarySecret,
        "secret-host.example"
      ]);
      assert.doesNotThrow(() => JSON.parse(parsedProxyEnvelope.bodyText));

      upstreamMode = "redirect";
      const redirectResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: baseHeaders,
        body: validProxyPayload
      });
      assert.equal(redirectResponse.status, 502);
      assert.equal(redirectResponse.headers["x-openhex-proxy-error"], "1");
      assert.equal(JSON.parse(redirectResponse.bodyText).error.code, "TRANSPORT_SECURITY_VIOLATION");
      assertNoSecretLeaked("proxy 3xx error", redirectResponse.bodyText, [canarySecret]);

      upstreamMode = "oversized_response";
      const oversizedUpstreamResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: baseHeaders,
        body: validProxyPayload
      });
      assert.equal(oversizedUpstreamResponse.status, 502);
      assert.equal(oversizedUpstreamResponse.headers["x-openhex-proxy-error"], "1");
      assert.equal(
        JSON.parse(oversizedUpstreamResponse.bodyText).error.code,
        "PROXY_PAYLOAD_TOO_LARGE"
      );

      // Chunked request exceeding proxyMaxRequestBytes flushes HTTP 413 before socket destroy.
      const chunked413Response = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: { ...baseHeaders, "Transfer-Encoding": "chunked" },
        body: JSON.stringify({
          targetUrl: "https://secret-host.example/v1/chat/completions",
          headers: {},
          body: { padding: "z".repeat(2048) },
          correlation
        })
      });
      assert.equal(chunked413Response.status, 413);
      assert.equal(chunked413Response.headers["x-openhex-proxy-error"], "1");
      assert.equal(JSON.parse(chunked413Response.bodyText).error.code, "PROXY_PAYLOAD_TOO_LARGE");
    } finally {
      await launchResult.value.close();
    }
  });

  test("does not prematurely abort after req.complete and propagates close() abort cleanly to in-flight upstream fetches", async () => {
    const port = await allocateLoopbackPort();
    let fetchAbortedOnClose = false;
    let resolveInFlightStarted;
    const inFlightStarted = new Promise((resolve) => {
      resolveInFlightStarted = resolve;
    });
    let callNumber = 0;

    const launchResult = await startLocalLauncherServer({
      port,
      fetchFn: async (_url, init) => {
        callNumber += 1;
        if (callNumber === 1) {
          await new Promise((resolve) => setTimeout(resolve, 40));
          assert.equal(init.signal.aborted, false);
          return new Response(JSON.stringify({ ok: true }), {
            status: 200,
            headers: { "content-type": "application/json" }
          });
        }
        resolveInFlightStarted();
        return await new Promise((_resolve, reject) => {
          init.signal.addEventListener("abort", () => {
            fetchAbortedOnClose = true;
            reject(new DOMException("Aborted", "AbortError"));
          });
        });
      }
    });
    assert.equal(launchResult.ok, true);

    const correlation = createCorrelationContext();
    const requestOptions = {
      method: "POST",
      path: "/api/llm/proxy",
      headers: {
        Host: `127.0.0.1:${port}`,
        Origin: `http://127.0.0.1:${port}`,
        "Content-Type": "application/json",
        ...buildCorrelationHeaders(correlation)
      },
      body: JSON.stringify({
        targetUrl: "https://api.openai.com/v1/chat/completions",
        headers: { Authorization: "Bearer test-secret" },
        body: { model: "gpt-4o" },
        correlation
      })
    };

    const completedResponse = await sendRawHttpRequest(port, requestOptions);
    assert.equal(completedResponse.status, 200);

    const hangingRequestPromise = sendRawHttpRequest(port, requestOptions).catch(() => null);
    await inFlightStarted;
    await launchResult.value.close();
    await hangingRequestPromise;
    assert.equal(fetchAbortedOnClose, true);
  });
});

/** G-4 & INV-6: static asset containment, MIME types, and `.openhex` archive packing/serving. */
describe("Static asset containment and .openhex packer/endpoint (G-4, INV-6)", () => {
  test("serves index.html and application/wasm, supports HEAD, rejects 405, and blocks traversal and symlink escapes", async () => {
    const temporary = createTemporaryDirectory("launcher-static");
    const webDirectory = path.join(temporary.directoryPath, "web");
    const outsideDirectory = path.join(temporary.directoryPath, "outside");
    fs.mkdirSync(path.join(webDirectory, "subdir"), { recursive: true });
    fs.mkdirSync(outsideDirectory, { recursive: true });
    fs.writeFileSync(path.join(webDirectory, "index.html"), "<html>ok</html>", "utf8");
    fs.writeFileSync(path.join(webDirectory, "engine.wasm"), Buffer.from([0x00, 0x61, 0x73, 0x6d]));
    fs.writeFileSync(path.join(outsideDirectory, "secret.txt"), "OUTSIDE_SECRET", "utf8");
    const createdSymlink = tryCreateDirectoryLink(
      outsideDirectory,
      path.join(webDirectory, "escape_link")
    );

    const port = await allocateLoopbackPort();
    const launchResult = await startLocalLauncherServer({ port, webDistDir: webDirectory });
    assert.equal(launchResult.ok, true);

    try {
      const hostHeader = { Host: `127.0.0.1:${port}` };
      const indexResponse = await sendRawHttpRequest(port, { path: "/", headers: hostHeader });
      assert.equal(indexResponse.status, 200);
      assert.equal(indexResponse.bodyText, "<html>ok</html>");

      const wasmResponse = await sendRawHttpRequest(port, {
        path: "/engine.wasm",
        headers: hostHeader
      });
      assert.equal(wasmResponse.status, 200);
      assert.equal(wasmResponse.headers["content-type"], "application/wasm");

      const headResponse = await sendRawHttpRequest(port, {
        method: "HEAD",
        path: "/engine.wasm",
        headers: hostHeader
      });
      assert.equal(headResponse.status, 200);
      assert.equal(headResponse.bodyBuffer.length, 0);

      const postStaticResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/index.html",
        headers: hostHeader
      });
      assert.equal(postStaticResponse.status, 405);

      const rejectedPaths = [
        { label: "protocol-relative path", path: "//evil.example/index.html", expected: [400] },
        { label: "unexpected query string", path: "/index.html?x=1", expected: [400] },
        { label: "malformed percent encoding", path: "/%E0%A4%A", expected: [400] },
        { label: "encoded parent traversal", path: "/%2e%2e/outside/secret.txt", expected: [400, 403] },
        ...(createdSymlink
          ? [{ label: "symlink/junction escape", path: "/escape_link/secret.txt", expected: [403] }]
          : []),
        { label: "missing asset", path: "/missing.js", expected: [404] },
        { label: "directory target", path: "/subdir", expected: [404] }
      ];

      for (const pathCase of rejectedPaths) {
        const response = await sendRawHttpRequest(port, { path: pathCase.path, headers: hostHeader });
        assert.equal(
          pathCase.expected.includes(response.status),
          true,
          `${pathCase.label}: got HTTP ${response.status}`
        );
        assertNoSecretLeaked(pathCase.label, response.bodyText, ["OUTSIDE_SECRET"]);
      }
    } finally {
      await launchResult.value.close();
      temporary.cleanup();
    }
  });

  test("packs minimal scenario dir with UTF-8 flag and canonical order, loads into real open-hex-stdio-host, and serves /api/scenario.openhex", async () => {
    const temporary = createTemporaryDirectory("zip-roundtrip");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "scenario")
      );
      const packedResult = await packScenarioDirToOpenHexBytes(scenarioDirectory);
      assert.equal(packedResult.ok, true);

      const entries = parseZipLocalEntries(packedResult.value);
      assert.ok(entries.length >= 10);
      const entryNames = entries.map((entry) => entry.name);
      const sortedNames = [...entryNames].sort((left, right) => (left < right ? -1 : left > right ? 1 : 0));
      assert.deepEqual(entryNames, sortedNames);
      for (const entry of entries) {
        assert.equal((entry.flags & 0x0800) !== 0, true, `UTF-8 flag set on ${entry.name}`);
        assert.equal(entry.name.startsWith("./"), false);
        assert.equal(entry.name.endsWith("/"), false);
        assert.equal(entry.name.includes("\\"), false);
      }

      // Round-trip packed archive bytes directly into real open-hex-stdio-host.
      const transportResult = await createStdioEngineTransport({
        engineBin: resolveBuiltStdioHostBinary()
      });
      assert.equal(transportResult.ok, true);
      try {
        const initResult = await transportResult.value.initMatch(
          {
            kind: "open_hex_archive_base64",
            openhex_base64: Buffer.from(packedResult.value).toString("base64")
          },
          DEFAULT_MATCH_SEED
        );
        assert.equal(initResult.ok, true);
        assert.equal(initResult.value.active_power, "uk");
      } finally {
        await transportResult.value.shutdown();
      }

      // Serve over GET /api/scenario.openhex and verify cache eviction after broken-dir recovery.
      const brokenDirectory = path.join(temporary.directoryPath, "recoverable_scenario");
      fs.mkdirSync(brokenDirectory, { recursive: true });
      const forbiddenBidiFile = path.join(brokenDirectory, "bad\u202ename.json");
      fs.writeFileSync(forbiddenBidiFile, "{}", "utf8");

      const port = await allocateLoopbackPort();
      const launcher = await startLocalLauncherServer({ port, scenarioDir: brokenDirectory });
      assert.equal(launcher.ok, true);
      try {
        const headers = { Host: `127.0.0.1:${port}` };
        const failedResponse = await sendRawHttpRequest(port, {
          path: "/api/scenario.openhex",
          headers
        });
        assert.ok(failedResponse.status >= 400);

        fs.rmSync(forbiddenBidiFile, { force: true });
        writeMinimalLandScenarioDirectory(brokenDirectory);

        const recoveredResponse = await sendRawHttpRequest(port, {
          path: "/api/scenario.openhex",
          headers
        });
        assert.equal(recoveredResponse.status, 200);
        assert.equal(recoveredResponse.headers["content-type"], "application/octet-stream");
        assert.equal(recoveredResponse.bodyBuffer.subarray(0, 4).toString("binary"), "PK\x03\x04");
      } finally {
        await launcher.value.close();
      }
    } finally {
      temporary.cleanup();
    }
  });

  test("rejects Cut 1 packer limit violations (entry count > 1024, segment depth > 32, forbidden characters, and symlinks)", async () => {
    const temporary = createTemporaryDirectory("zip-limits");
    try {
      const tooManyEntriesDirectory = path.join(temporary.directoryPath, "too_many");
      fs.mkdirSync(tooManyEntriesDirectory, { recursive: true });
      for (let i = 0; i < 1025; i += 1) {
        fs.writeFileSync(path.join(tooManyEntriesDirectory, `f_${i}.txt`), "x");
      }
      const tooManyResult = await packScenarioDirToOpenHexBytes(tooManyEntriesDirectory);
      assert.equal(tooManyResult.ok, false);
      assert.equal(tooManyResult.error.code, "SCENARIO_ARCHIVE_ERROR");

      const tooDeepDirectory = path.join(temporary.directoryPath, "too_deep");
      let nestedPath = tooDeepDirectory;
      for (let i = 0; i < 33; i += 1) {
        nestedPath = path.join(nestedPath, "d");
      }
      fs.mkdirSync(nestedPath, { recursive: true });
      fs.writeFileSync(path.join(nestedPath, "leaf.json"), "{}");
      const tooDeepResult = await packScenarioDirToOpenHexBytes(tooDeepDirectory);
      assert.equal(tooDeepResult.ok, false);
      assert.equal(tooDeepResult.error.code, "SCENARIO_ARCHIVE_ERROR");

      const bidiDirectory = path.join(temporary.directoryPath, "bidi_dir");
      fs.mkdirSync(bidiDirectory, { recursive: true });
      fs.writeFileSync(path.join(bidiDirectory, "bad\u202ename.json"), "{}");
      const bidiResult = await packScenarioDirToOpenHexBytes(bidiDirectory);
      assert.equal(bidiResult.ok, false);
      assert.equal(bidiResult.error.code, "SCENARIO_ARCHIVE_ERROR");

      const symlinkDirectory = path.join(temporary.directoryPath, "symlink_dir");
      const targetDirectory = path.join(temporary.directoryPath, "symlink_target");
      fs.mkdirSync(symlinkDirectory, { recursive: true });
      fs.mkdirSync(targetDirectory, { recursive: true });
      if (tryCreateDirectoryLink(targetDirectory, path.join(symlinkDirectory, "linked"))) {
        const symlinkResult = await packScenarioDirToOpenHexBytes(symlinkDirectory);
        assert.equal(symlinkResult.ok, false);
        assert.equal(symlinkResult.error.code, "SCENARIO_ARCHIVE_ERROR");
      }
    } finally {
      temporary.cleanup();
    }
  });
});
