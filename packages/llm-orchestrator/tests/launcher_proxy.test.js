/**
 * Offline loopback integration tests for same-origin `POST /api/llm/proxy`
 * security validation, header hygiene, secret scrubbing, byte caps, timeouts,
 * and client/server abort propagation (`design.md` §2.3.3; covers `G-4`, `INV-2`, `INV-6`).
 */

import assert from "node:assert/strict";
import http from "node:http";
import { describe, test } from "node:test";
import { startLocalLauncherServer } from "../dist/node/index.js";
import { createCorrelationContext } from "./config_fixtures.js";
import {
  allocateLoopbackPort,
  assertNoSecretLeaked,
  sendRawHttpRequest
} from "./test_env_helpers.js";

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
