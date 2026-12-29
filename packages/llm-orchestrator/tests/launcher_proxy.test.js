/**
 * Offline loopback integration tests for same-origin `POST /api/llm/proxy`
 * security validation, header hygiene, secret scrubbing, byte caps, timeouts,
 * and client/server abort propagation (`design.md` §2.3.3; covers `G-4`, `INV-2`, `INV-6`).
 */

import assert from "node:assert/strict";
import http from "node:http";
import net from "node:net";
import { describe, test } from "node:test";
import { startLocalLauncherServer } from "../dist/node/index.js";
import { createCorrelationContext } from "./config_fixtures.js";
import {
  allocateLoopbackPort,
  assertNoSecretLeaked,
  sendRawHttpRequest
} from "./test_env_helpers.js";
import { EventEmitter } from "node:events";
import { Readable } from "node:stream";
import { handleProxyLlmRequest } from "../dist/node/launcher_proxy.js";

/** Builds the 6 browser-to-proxy correlation headers matching a `CorrelationContext`. */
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

/** Builds standard valid same-origin proxy request headers for `port` and `correlation`. */
function buildValidProxyHeaders(port, correlation, extra = {}) {
  return {
    Host: `127.0.0.1:${port}`,
    Origin: `http://127.0.0.1:${port}`,
    "Sec-Fetch-Site": "same-origin",
    "Content-Type": "application/json; charset=utf-8",
    ...buildCorrelationHeaders(correlation),
    ...extra
  };
}

/** G-4, INV-2 & INV-6: same-origin proxy security validation and request schema enforcement. */
describe("POST /api/llm/proxy origin, method, and payload security (G-4, INV-2, INV-6)", () => {
  /** Verifies missing/bad Origin, Sec-Fetch-Site, method, MIME, bad JSON, unknown keys, body type, targetUrl, headers, and timeoutMs fail closed. */
  test("rejects invalid Origin, Sec-Fetch-Site, method, MIME, payload schema, targetUrl, CRLF headers, and timeoutMs", async () => {
    const port = await allocateLoopbackPort();
    const launcher = await startLocalLauncherServer({ port });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const basePayload = {
        targetUrl: "https://api.openai.com/v1/chat/completions",
        headers: { Authorization: "Bearer secret" },
        body: { model: "gpt-4o" },
        correlation
      };
      const validHeaders = buildValidProxyHeaders(port, correlation);

      const rejectedCases = [
        { label: "missing Origin", method: "POST", headers: { Host: `127.0.0.1:${port}`, "Content-Type": "application/json", ...buildCorrelationHeaders(correlation) }, body: JSON.stringify(basePayload), statuses: [403], code: "PROXY_ORIGIN_FORBIDDEN" },
        { label: "null Origin", method: "POST", headers: { ...validHeaders, Origin: "null" }, body: JSON.stringify(basePayload), statuses: [403], code: "PROXY_ORIGIN_FORBIDDEN" },
        { label: "cross-site Sec-Fetch-Site", method: "POST", headers: { ...validHeaders, "Sec-Fetch-Site": "cross-site" }, body: JSON.stringify(basePayload), statuses: [403], code: "PROXY_ORIGIN_FORBIDDEN" },
        { label: "GET method rejected", method: "GET", headers: { Host: `127.0.0.1:${port}`, Origin: `http://127.0.0.1:${port}` }, body: undefined, statuses: [405], code: "INVALID_CONFIGURATION" },
        { label: "non-JSON Content-Type", method: "POST", headers: { ...validHeaders, "Content-Type": "text/plain" }, body: JSON.stringify(basePayload), statuses: [400, 403, 415], codes: ["INVALID_CONFIGURATION", "PROXY_ORIGIN_FORBIDDEN"] },
        { label: "malformed JSON non-reflecting", method: "POST", headers: validHeaders, body: "{CANARY_MALFORMED_SECRET", statuses: [400], code: "INVALID_CONFIGURATION" },
        { label: "unknown ProxyLlmRequest key", method: "POST", headers: validHeaders, body: JSON.stringify({ ...basePayload, unexpectedKey: true }), statuses: [400], code: "INVALID_CONFIGURATION" },
        { label: "non-plain-object body array", method: "POST", headers: validHeaders, body: JSON.stringify({ ...basePayload, body: [1, 2] }), statuses: [400], code: "INVALID_CONFIGURATION" },
        { label: "correlation header mismatch", method: "POST", headers: buildValidProxyHeaders(port, { ...correlation, attempt: 99 }), body: JSON.stringify(basePayload), statuses: [400], code: "INVALID_CONFIGURATION" },
        { label: "remote HTTP targetUrl", method: "POST", headers: validHeaders, body: JSON.stringify({ ...basePayload, targetUrl: "http://api.openai.com/v1/chat/completions" }), statuses: [400, 403], code: "TRANSPORT_SECURITY_VIOLATION" },
        { label: "CRLF header injection", method: "POST", headers: validHeaders, body: JSON.stringify({ ...basePayload, headers: { "X-Bad": "a\r\nb" } }), statuses: [400], code: "INVALID_CONFIGURATION" },
        { label: "non-positive timeoutMs", method: "POST", headers: validHeaders, body: JSON.stringify({ ...basePayload, timeoutMs: 0 }), statuses: [400], code: "INVALID_CONFIGURATION" }
      ];

      for (const proxyCase of rejectedCases) {
        const response = await sendRawHttpRequest(port, {
          method: proxyCase.method,
          path: "/api/llm/proxy",
          headers: proxyCase.headers,
          body: proxyCase.body
        });
        assert.equal(proxyCase.statuses.includes(response.status), true, `${proxyCase.label}: HTTP ${response.status}`);
        assert.equal(response.headers["access-control-allow-origin"], undefined, proxyCase.label);
        assert.equal(response.headers["x-openhex-proxy-error"], "1", proxyCase.label);
        const allowedCodes = proxyCase.codes ?? [proxyCase.code];
        assert.equal(
          allowedCodes.includes(JSON.parse(response.bodyText).error.code),
          true,
          proxyCase.label
        );
        assertNoSecretLeaked(proxyCase.label, response.bodyText, ["CANARY_MALFORMED_SECRET"]);
      }
    } finally {
      await launcher.value.close();
    }
  });
});

/** G-4, INV-2 & INV-6: proxy forwarding, upstream wrapping, redirects, timeouts, and byte caps. */
describe("POST /api/llm/proxy forwarding, wrapping, timeouts, and byte caps (G-4, INV-2, INV-6)", () => {
  /** Verifies valid forwarding strips ambient headers, allowlists response headers, and scrubs JSON string leaves. */
  test("forwards valid proxied calls stripping ambient headers and scrubbing 200 JSON string leaves cleanly", async () => {
    const port = await allocateLoopbackPort();
    const capturedCalls = [];
    const canarySecret = "sk-proxy-canary-secret-12345";
    const launcher = await startLocalLauncherServer({
      port,
      fetchFn: async (url, init) => {
        capturedCalls.push({ url: String(url), init });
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
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const response = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: JSON.stringify({
          targetUrl: "https://secret-host.example/v1/chat/completions",
          headers: {
            Authorization: `Bearer ${canarySecret}`,
            Host: "spoofed.example",
            Cookie: "secret=1",
            "X-OpenHex-Correlation-Match-Id": "strip-me"
          },
          body: { model: "gpt-4o" },
          correlation
        })
      });
      assert.equal(response.status, 200);
      assert.equal(response.headers["x-openhex-proxy-error"], undefined);
      assert.equal(capturedCalls[0].init.method, "POST");
      assert.equal(capturedCalls[0].init.redirect, "manual");
      const upstreamHeaders = new Headers(capturedCalls[0].init.headers);
      assert.equal(upstreamHeaders.get("host"), null);
      assert.equal(upstreamHeaders.get("cookie"), null);
      assert.equal(upstreamHeaders.get("x-openhex-correlation-match-id"), null);
      assert.equal(upstreamHeaders.get("content-type"), "application/json");

      const envelope = JSON.parse(response.bodyText);
      assert.equal(envelope.headers["x-request-id"], "req-abc");
      assert.equal(envelope.headers["set-cookie"], undefined);
      assertNoSecretLeaked("proxy 200 bodyText", envelope.bodyText, [canarySecret, "secret-host.example"]);
      assert.doesNotThrow(() => JSON.parse(envelope.bodyText));
    } finally {
      await launcher.value.close();
    }
  });

  /** Verifies upstream non-2xx responses wrap inside HTTP 200 ProxyLlmResponse without X-OpenHex-Proxy-Error. */
  test("wraps upstream 429 and 401 errors inside HTTP 200 ProxyLlmResponse with scrubbed error text", async () => {
    const port = await allocateLoopbackPort();
    const canarySecret = "sk-proxy-upstream-err-99";
    let callNumber = 0;
    const launcher = await startLocalLauncherServer({
      port,
      fetchFn: async () => {
        callNumber += 1;
        return new Response(`upstream rejected ${canarySecret}`, {
          status: callNumber === 1 ? 429 : 401,
          headers: { "retry-after": "5" }
        });
      }
    });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      for (const expectedUpstreamStatus of [429, 401]) {
        const response = await sendRawHttpRequest(port, {
          method: "POST",
          path: "/api/llm/proxy",
          headers: buildValidProxyHeaders(port, correlation),
          body: JSON.stringify({
            targetUrl: "https://api.openai.com/v1/chat/completions",
            headers: { Authorization: `Bearer ${canarySecret}` },
            body: { model: "gpt-4o" },
            correlation
          })
        });
        assert.equal(response.status, 200);
        assert.equal(response.headers["x-openhex-proxy-error"], undefined);
        const envelope = JSON.parse(response.bodyText);
        assert.equal(envelope.status, expectedUpstreamStatus);
        assertNoSecretLeaked("upstream error bodyText", envelope.bodyText, [canarySecret]);
      }
    } finally {
      await launcher.value.close();
    }
  });

  /** Verifies upstream 3xx redirects fail with 502 TRANSPORT_SECURITY_VIOLATION and clamped timeouts fail with 504. */
  test("maps blocked upstream 3xx redirects to 502 and clamped upstream timeouts to 504", async () => {
    const port = await allocateLoopbackPort();
    const canarySecret = "sk-proxy-redir-secret-11";
    let mode = "redirect";
    const launcher = await startLocalLauncherServer({
      port,
      callTimeoutMs: 60,
      fetchFn: async (_url, init) => {
        if (mode === "redirect") {
          return new Response(null, {
            status: 302,
            headers: { location: `https://evil.example/?token=${canarySecret}` }
          });
        }
        return await new Promise((_resolve, reject) => {
          init.signal.addEventListener("abort", () => reject(new DOMException("Timeout", "AbortError")));
        });
      }
    });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const payload = JSON.stringify({
        targetUrl: "https://api.openai.com/v1/chat/completions",
        headers: { Authorization: `Bearer ${canarySecret}` },
        body: { model: "gpt-4o" },
        correlation,
        timeoutMs: 999_999
      });

      const redirectResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: payload
      });
      assert.equal(redirectResponse.status, 502);
      assert.equal(redirectResponse.headers["x-openhex-proxy-error"], "1");
      assert.equal(JSON.parse(redirectResponse.bodyText).error.code, "TRANSPORT_SECURITY_VIOLATION");
      assertNoSecretLeaked("proxy 3xx error", redirectResponse.bodyText, [canarySecret]);

      mode = "timeout";
      const timeoutResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: payload
      });
      assert.equal(timeoutResponse.status, 504);
      assert.equal(timeoutResponse.headers["x-openhex-proxy-error"], "1");
    } finally {
      await launcher.value.close();
    }
  });

  /** Verifies chunked 413 request overflow skips fetchFn with Connection: close and envelope-overhead response overflow returns 502. */
  test("enforces chunked 413 request byte cap without calling fetchFn and 502 response envelope byte cap", async () => {
    const port = await allocateLoopbackPort();
    let fetchCalls = 0;
    const launcher = await startLocalLauncherServer({
      port,
      proxyMaxRequestBytes: 512,
      proxyMaxResponseBytes: 120,
      fetchFn: async () => {
        fetchCalls += 1;
        // Raw body is 100 bytes (< 120), but serialized ProxyLlmResponse JSON envelope exceeds 120 bytes.
        return new Response("a".repeat(100), {
          status: 200,
          headers: { "content-type": "application/json", "x-request-id": "req-overhead" }
        });
      }
    });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const chunked413 = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation, { "Transfer-Encoding": "chunked" }),
        body: JSON.stringify({
          targetUrl: "https://api.openai.com/v1/chat/completions",
          headers: {},
          body: { padding: "z".repeat(2048) },
          correlation
        })
      });
      assert.equal(chunked413.status, 413);
      assert.equal(chunked413.headers.connection, "close");
      assert.equal(chunked413.headers["x-openhex-proxy-error"], "1");
      assert.equal(JSON.parse(chunked413.bodyText).error.code, "PROXY_PAYLOAD_TOO_LARGE");
      assert.equal(fetchCalls, 0);

      const envelopeOverflow = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: JSON.stringify({
          targetUrl: "https://api.openai.com/v1/chat/completions",
          headers: {},
          body: { model: "gpt-4o" },
          correlation
        })
      });
      assert.equal(envelopeOverflow.status, 502);
      assert.equal(envelopeOverflow.headers["x-openhex-proxy-error"], "1");
      assert.equal(JSON.parse(envelopeOverflow.bodyText).error.code, "PROXY_PAYLOAD_TOO_LARGE");
    } finally {
      await launcher.value.close();
    }
  });
});

/** G-4 & INV-6: Node 22 req.complete non-premature abort, client-disconnect abort, and close() draining. */
describe("POST /api/llm/proxy abort and close lifecycle (G-4, INV-6)", () => {
  /** Verifies completed request body does not prematurely abort upstream fetch and mid-response client disconnect aborts it cleanly. */
  test("preserves upstream fetch after req.complete and aborts upstream fetch on mid-response client disconnect", async () => {
    const port = await allocateLoopbackPort();
    let callNumber = 0;
    let markDisconnectCallStarted;
    const disconnectCallStarted = new Promise((resolve) => {
      markDisconnectCallStarted = resolve;
    });
    let markClientDisconnectAborted;
    const clientDisconnectAborted = new Promise((resolve) => {
      markClientDisconnectAborted = resolve;
    });
    const launcher = await startLocalLauncherServer({
      port,
      fetchFn: async (_url, init) => {
        callNumber += 1;
        if (callNumber === 1 || callNumber === 3) {
          await new Promise((resolve) => setTimeout(resolve, 35));
          assert.equal(init.signal.aborted, false);
          return new Response(JSON.stringify({ ok: true }), { status: 200, headers: { "content-type": "application/json" } });
        }
        markDisconnectCallStarted();
        return await new Promise((_resolve, reject) => {
          init.signal.addEventListener(
            "abort",
            () => {
              markClientDisconnectAborted(true);
              reject(new DOMException("Client disconnected", "AbortError"));
            },
            { once: true }
          );
        });
      }
    });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const body = JSON.stringify({
        targetUrl: "https://api.openai.com/v1/chat/completions",
        headers: { Authorization: "Bearer secret" },
        body: { model: "gpt-4o" },
        correlation
      });
      const headers = buildValidProxyHeaders(port, correlation);

      const firstResponse = await sendRawHttpRequest(port, { method: "POST", path: "/api/llm/proxy", headers, body });
      assert.equal(firstResponse.status, 200);

      // Destroy active client socket mid-response and await abort signal deterministically (2000 ms deadline).
      const abortedClientRequest = http.request({ host: "127.0.0.1", port, method: "POST", path: "/api/llm/proxy", headers });
      abortedClientRequest.on("error", () => {});
      abortedClientRequest.end(body);
      await disconnectCallStarted;
      abortedClientRequest.destroy();
      let disconnectTimeout;
      const didAbort = await Promise.race([
        clientDisconnectAborted,
        new Promise((resolve) => {
          disconnectTimeout = setTimeout(() => resolve(false), 2_000);
        })
      ]);
      clearTimeout(disconnectTimeout);
      assert.equal(didAbort, true);

      const followUpResponse = await sendRawHttpRequest(port, { method: "POST", path: "/api/llm/proxy", headers, body });
      assert.equal(followUpResponse.status, 200);
    } finally {
      await launcher.value.close();
    }
  });

  /** Verifies LocalLauncherHandle.close() aborts in-flight upstream fetches and drains connections cleanly. */
  test("propagates close() abort to in-flight upstream fetches and drains cleanly", async () => {
    const port = await allocateLoopbackPort();
    let abortedOnClose = false;
    let markStarted;
    const started = new Promise((resolve) => {
      markStarted = resolve;
    });
    const launcher = await startLocalLauncherServer({
      port,
      fetchFn: async (_url, init) => {
        markStarted();
        return await new Promise((_resolve, reject) => {
          init.signal.addEventListener("abort", () => {
            abortedOnClose = true;
            reject(new DOMException("Shutdown", "AbortError"));
          });
        });
      }
    });
    assert.equal(launcher.ok, true);
    let closed = false;
    try {
      const correlation = createCorrelationContext();
      const pendingRequest = sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: JSON.stringify({
          targetUrl: "https://api.openai.com/v1/chat/completions",
          headers: { Authorization: "Bearer secret" },
          body: { model: "gpt-4o" },
          correlation
        })
      }).catch(() => null);
      await started;
      closed = true;
      await launcher.value.close();
      await pendingRequest;
      assert.equal(abortedOnClose, true);
    } finally {
      if (!closed) {
        await launcher.value.close();
      }
    }
  });
});

/** Code Critic regressions: GET 405 ordering, mid-body aborts, redirect cancel, stream caps, and Content-Length stripping. */
describe("Launcher proxy Code Critic regressions (CODE-052, CODE-053, CODE-054, CODE-055, CODE-087)", () => {
  /** CODE-052: Verifies GET /api/llm/proxy with omitted Origin returns 405 while mismatched Origin returns 403. */
  test("returns 405 for GET /api/llm/proxy without Origin and 403 when Origin is mismatched", async () => {
    const port = await allocateLoopbackPort();
    const launcher = await startLocalLauncherServer({ port });
    assert.equal(launcher.ok, true);
    try {
      const noOriginGet = await sendRawHttpRequest(port, {
        method: "GET",
        path: "/api/llm/proxy",
        headers: { Host: `127.0.0.1:${port}` }
      });
      assert.equal(noOriginGet.status, 405);
      assert.equal(noOriginGet.headers["x-openhex-proxy-error"], "1");

      const badOriginGet = await sendRawHttpRequest(port, {
        method: "GET",
        path: "/api/llm/proxy",
        headers: { Host: `127.0.0.1:${port}`, Origin: "http://evil.example" }
      });
      assert.equal(badOriginGet.status, 403);
      assert.equal(JSON.parse(badOriginGet.bodyText).error.code, "PROXY_ORIGIN_FORBIDDEN");
    } finally {
      await launcher.value.close();
    }
  });

  /** CODE-053: Verifies mid-body socket close and shutdown abort stop proxy processing without calling fetchFn. */
  test("aborts mid-body proxy uploads cleanly on socket close or shutdown without invoking fetchFn", async () => {
    const correlation = createCorrelationContext();
    const fullBody = JSON.stringify({
      targetUrl: "https://api.openai.com/v1/chat/completions",
      headers: { Authorization: "Bearer secret" },
      body: { model: "gpt-4o" },
      correlation
    });

    const port = await allocateLoopbackPort();
    let fetchCallCount = 0;
    const launcher = await startLocalLauncherServer({
      port,
      fetchFn: async () => {
        fetchCallCount += 1;
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { "content-type": "application/json" }
        });
      }
    });
    assert.equal(launcher.ok, true);
    let closed = false;
    try {
      const headers = buildValidProxyHeaders(port, correlation, {
        "Content-Length": String(Buffer.byteLength(fullBody, "utf8"))
      });
      // Destroy a client socket halfway through sending the request body.
      const abortedUpload = http.request({ host: "127.0.0.1", port, method: "POST", path: "/api/llm/proxy", headers });
      abortedUpload.on("error", () => {});
      abortedUpload.write(fullBody.slice(0, 24));
      await new Promise((resolve) => setTimeout(resolve, 25));
      abortedUpload.destroy();
      await new Promise((resolve) => setTimeout(resolve, 40));
      assert.equal(fetchCallCount, 0);

      // Valid complete neighbor succeeds with HTTP 200.
      const neighborResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: fullBody
      });
      assert.equal(neighborResponse.status, 200);
      assert.equal(fetchCallCount, 1);

      // Hold a second partial upload open while launcher.close() aborts shutdownSignal before remaining bytes arrive.
      const rawSocket = net.createConnection({ host: "127.0.0.1", port });
      rawSocket.on("error", () => {});
      await new Promise((resolve) => rawSocket.once("connect", resolve));
      const headerLines = [
        "POST /api/llm/proxy HTTP/1.1",
        `Host: 127.0.0.1:${port}`,
        `Origin: http://127.0.0.1:${port}`,
        "Sec-Fetch-Site: same-origin",
        "Content-Type: application/json",
        ...Object.entries(buildCorrelationHeaders(correlation)).map(([key, headerValue]) => `${key}: ${headerValue}`),
        `Content-Length: ${Buffer.byteLength(fullBody, "utf8")}`,
        "",
        ""
      ].join("\r\n");
      rawSocket.write(headerLines + fullBody.slice(0, 24));
      await new Promise((resolve) => setTimeout(resolve, 25));

      closed = true;
      const closePromise = launcher.value.close();
      await new Promise((resolve) => setTimeout(resolve, 15));
      if (!rawSocket.destroyed) {
        rawSocket.write(fullBody.slice(24));
      }
      await closePromise;
      rawSocket.destroy();
      assert.equal(fetchCallCount, 1);
    } finally {
      if (!closed) {
        await launcher.value.close();
      }
    }
  });

  /** CODE-054: Verifies blocked 3xx upstream redirects cancel upstreamResponse.body while valid 200 reads cleanly. */
  test("cancels upstreamResponse.body stream when blocking disallowed 3xx redirects", async () => {
    const port = await allocateLoopbackPort();
    let cancelCount = 0;
    let callNumber = 0;
    const launcher = await startLocalLauncherServer({
      port,
      fetchFn: async () => {
        callNumber += 1;
        if (callNumber === 1) {
          const redirectStream = new ReadableStream({
            start(controller) {
              controller.enqueue(new Uint8Array([0x72, 0x65, 0x64, 0x69, 0x72]));
            },
            cancel() {
              cancelCount += 1;
            }
          });
          return new Response(redirectStream, {
            status: 302,
            headers: { location: "https://evil.example/redirect" }
          });
        }
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { "content-type": "application/json" }
        });
      }
    });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const requestBody = JSON.stringify({
        targetUrl: "https://api.openai.com/v1/chat/completions",
        headers: { Authorization: "Bearer secret" },
        body: { model: "gpt-4o" },
        correlation
      });
      const redirectResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: requestBody
      });
      assert.equal(redirectResponse.status, 502);
      assert.equal(JSON.parse(redirectResponse.bodyText).error.code, "TRANSPORT_SECURITY_VIOLATION");
      assert.ok(cancelCount >= 1, `Expected upstream redirect body cancel, got ${cancelCount}`);

      const neighborResponse = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: requestBody
      });
      assert.equal(neighborResponse.status, 200);
    } finally {
      await launcher.value.close();
    }
  });

  /** CODE-055: Verifies streaming upstream chunk overflow cancels reader (502) and fetchFn errors return scrubbed 502. */
  test("cancels streaming upstream overflow exceeding proxyMaxResponseBytes and scrubs non-timeout fetchFn errors", async () => {
    const port = await allocateLoopbackPort();
    const secretCanary = "sk-proxy-stream-error-canary-55";
    let streamCancelCount = 0;
    let callNumber = 0;
    const launcher = await startLocalLauncherServer({
      port,
      proxyMaxResponseBytes: 64,
      fetchFn: async () => {
        callNumber += 1;
        if (callNumber === 1) {
          let emittedChunks = 0;
          const oversizedStream = new ReadableStream({
            pull(controller) {
              emittedChunks += 1;
              if (emittedChunks <= 4) {
                controller.enqueue(new Uint8Array(32).fill(0x61));
              } else {
                controller.close();
              }
            },
            cancel() {
              streamCancelCount += 1;
            }
          });
          return new Response(oversizedStream, {
            status: 200,
            headers: { "content-type": "application/json" }
          });
        }
        throw new TypeError(`socket reset while sending ${secretCanary}`);
      }
    });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const requestBody = JSON.stringify({
        targetUrl: "https://api.openai.com/v1/chat/completions",
        headers: { Authorization: `Bearer ${secretCanary}` },
        body: { model: "gpt-4o" },
        correlation
      });

      const streamOverflow = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: requestBody
      });
      assert.equal(streamOverflow.status, 502);
      assert.equal(streamOverflow.headers["x-openhex-proxy-error"], "1");
      assert.equal(JSON.parse(streamOverflow.bodyText).error.code, "PROXY_PAYLOAD_TOO_LARGE");
      assert.ok(streamCancelCount >= 1);

      const networkError = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: requestBody
      });
      assert.equal(networkError.status, 502);
      assert.equal(networkError.headers["x-openhex-proxy-error"], "1");
      assert.equal(JSON.parse(networkError.bodyText).error.code, "PROVIDER_TRANSIENT_ERROR");
      assertNoSecretLeaked("proxy network error", networkError.bodyText, [secretCanary]);
    } finally {
      await launcher.value.close();
    }
  });

  /** CODE-087: Verifies caller-supplied Content-Length in ProxyLlmRequest.headers is stripped before forwarding. */
  test("strips caller-supplied content-length header from ProxyLlmRequest.headers while preserving safe headers", async () => {
    const port = await allocateLoopbackPort();
    let forwardedHeaders = null;
    const launcher = await startLocalLauncherServer({
      port,
      fetchFn: async (_url, init) => {
        forwardedHeaders = new Headers(init.headers);
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { "content-type": "application/json" }
        });
      }
    });
    assert.equal(launcher.ok, true);
    try {
      const correlation = createCorrelationContext();
      const response = await sendRawHttpRequest(port, {
        method: "POST",
        path: "/api/llm/proxy",
        headers: buildValidProxyHeaders(port, correlation),
        body: JSON.stringify({
          targetUrl: "https://api.openai.com/v1/chat/completions",
          headers: {
            "Content-Length": "99999",
            "X-Custom-Trace": "keep-me"
          },
          body: { model: "gpt-4o" },
          correlation
        })
      });
      assert.equal(response.status, 200);
      assert.ok(forwardedHeaders);
      assert.equal(forwardedHeaders.get("content-length"), null);
      assert.equal(forwardedHeaders.get("x-custom-trace"), "keep-me");
    } finally {
      await launcher.value.close();
    }
  });
});

/** Builds a minimal mock IncomingMessage and ServerResponse pair for direct handleProxyLlmRequest tests. */
function createDirectProxyIo(headers, bodyText) {
  const mockRequest = Readable.from([Buffer.from(bodyText, "utf8")]);
  mockRequest.method = "POST";
  mockRequest.headers = headers;
  mockRequest.complete = false;
  mockRequest.socket = { destroy() {} };
  mockRequest.once("end", () => {
    mockRequest.complete = true;
  });

  const mockResponse = new EventEmitter();
  mockResponse.writableEnded = false;
  mockResponse.destroyed = false;
  mockResponse.closed = false;
  mockResponse.statusCode = 0;
  mockResponse.writtenHeaders = {};
  mockResponse.bodyText = "";
  mockResponse.writeHead = (statusCode, responseHeaders) => {
    mockResponse.statusCode = statusCode;
    mockResponse.writtenHeaders = responseHeaders ?? {};
    return mockResponse;
  };
  mockResponse.end = (chunk, callback) => {
    if (typeof chunk === "string") {
      mockResponse.bodyText += chunk;
    } else if (Buffer.isBuffer(chunk)) {
      mockResponse.bodyText += chunk.toString("utf8");
    }
    mockResponse.writableEnded = true;
    if (typeof callback === "function") {
      callback();
    }
    return mockResponse;
  };
  return { mockRequest, mockResponse };
}

/** Repair Round 2 regression (G-4, INV-6, CODE-022): array-valued Origin and Sec-Fetch-Site headers must fail closed with 403. */
describe("Launcher proxy Repair Round 2 regressions (CODE-022)", () => {
  /** CODE-022: Verifies array-valued Origin or Sec-Fetch-Site headers fail closed with HTTP 403 while single-value headers succeed. */
  test("rejects array-valued Origin and Sec-Fetch-Site headers with HTTP 403 while allowing valid single-value headers", async () => {
    const boundPort = 41731;
    const correlation = createCorrelationContext();
    const requestBody = JSON.stringify({
      targetUrl: "https://api.openai.com/v1/chat/completions",
      headers: { Authorization: "Bearer secret" },
      body: { model: "gpt-4o" },
      correlation
    });
    const baseLowerHeaders = {
      host: `127.0.0.1:${boundPort}`,
      origin: `http://127.0.0.1:${boundPort}`,
      "sec-fetch-site": "same-origin",
      "content-type": "application/json; charset=utf-8",
      "x-openhex-correlation-match-id": correlation.match_id,
      "x-openhex-correlation-turn-seq": String(correlation.turn_seq),
      "x-openhex-correlation-major-power-id": correlation.major_power_id,
      "x-openhex-correlation-stage-id": correlation.stage_id,
      "x-openhex-correlation-role-id": correlation.role_id,
      "x-openhex-correlation-attempt": String(correlation.attempt)
    };

    const arrayHeaderCases = [
      {
        label: "array-valued origin header",
        headers: {
          ...baseLowerHeaders,
          origin: [`http://127.0.0.1:${boundPort}`, "https://evil.example"]
        }
      },
      {
        label: "array-valued sec-fetch-site header",
        headers: {
          ...baseLowerHeaders,
          "sec-fetch-site": ["same-origin", "cross-site"]
        }
      }
    ];

    for (const headerCase of arrayHeaderCases) {
      let fetchCalls = 0;
      const { mockRequest, mockResponse } = createDirectProxyIo(headerCase.headers, requestBody);
      await handleProxyLlmRequest(mockRequest, mockResponse, {
        boundPort,
        callTimeoutMs: 5_000,
        proxyMaxRequestBytes: 1_048_576,
        proxyMaxResponseBytes: 1_048_576,
        fetchFn: async () => {
          fetchCalls += 1;
          return new Response(JSON.stringify({ ok: true }), {
            status: 200,
            headers: { "content-type": "application/json" }
          });
        },
        shutdownSignal: new AbortController().signal
      });
      assert.equal(mockResponse.statusCode, 403, headerCase.label);
      assert.equal(
        JSON.parse(mockResponse.bodyText).error.code,
        "PROXY_ORIGIN_FORBIDDEN",
        headerCase.label
      );
      assert.equal(fetchCalls, 0, headerCase.label);
    }

    let neighborFetchCalls = 0;
    const { mockRequest: validRequest, mockResponse: validResponse } = createDirectProxyIo(
      baseLowerHeaders,
      requestBody
    );
    await handleProxyLlmRequest(validRequest, validResponse, {
      boundPort,
      callTimeoutMs: 5_000,
      proxyMaxRequestBytes: 1_048_576,
      proxyMaxResponseBytes: 1_048_576,
      fetchFn: async () => {
        neighborFetchCalls += 1;
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { "content-type": "application/json" }
        });
      },
      shutdownSignal: new AbortController().signal
    });
    assert.equal(validResponse.statusCode, 200);
    assert.equal(neighborFetchCalls, 1);
  });
});
