/**
 * Offline unit tests for outbound URL security (`validateOutboundUrl`) and
 * longest-first credential/endpoint redaction (`scrubSecrets`)
 * (`design.md` §2.3.2; covers `G-3`, `INV-2`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { scrubSecrets, validateOutboundUrl } from "../dist/browser/index.js";
import { assertNoSecretLeaked } from "./test_env_helpers.js";

/** G-3 & INV-2: outbound URL validation and longest-first secret redaction. */
describe("validateOutboundUrl and scrubSecrets (G-3, INV-2)", () => {
  /** Verifies canonical HTTPS and loopback HTTP endpoints normalize trailing slashes cleanly. */
  test("accepts canonical https and loopback http endpoints while normalizing trailing slashes", () => {
    const validUrlCases = [
      { raw: "https://api.openai.com/v1/", canonical: "https://api.openai.com/v1", isLoopback: false },
      { raw: "http://127.0.0.1:11434/v1/", canonical: "http://127.0.0.1:11434/v1", isLoopback: true },
      { raw: "http://localhost:8080/v1", canonical: "http://localhost:8080/v1", isLoopback: true },
      { raw: "http://[::1]:11434/v1/", canonical: "http://[::1]:11434/v1", isLoopback: true }
    ];
    for (const urlCase of validUrlCases) {
      const validationResult = validateOutboundUrl(urlCase.raw);
      assert.equal(validationResult.ok, true, urlCase.raw);
      assert.equal(validationResult.value.canonicalUrl, urlCase.canonical);
      assert.equal(validationResult.value.isLoopback, urlCase.isLoopback);
    }
  });

  /** Verifies disallowed schemes, remote HTTP, userinfo, queries, and fragments fail closed without secret reflection. */
  test("rejects remote HTTP, disallowed schemes, userinfo, queries, and fragments without reflecting secrets", () => {
    const rejectedUrls = [
      "http://api.openai.com/v1",
      "ftp://api.openai.com/v1",
      "file:///etc/passwd",
      "https://operator:CANARY_USERINFO_SECRET@api.openai.com/v1",
      "https://api.openai.com/v1?api_key=CANARY_QUERY_SECRET",
      "https://api.openai.com/v1#CANARY_FRAGMENT",
      "not-a-valid-url"
    ];
    for (const rejectedUrl of rejectedUrls) {
      const validationResult = validateOutboundUrl(rejectedUrl);
      assert.equal(validationResult.ok, false, rejectedUrl);
      assert.equal(validationResult.error.code, "TRANSPORT_SECURITY_VIOLATION", rejectedUrl);
      assertNoSecretLeaked("validateOutboundUrl error", validationResult.error.message, [
        "CANARY_USERINFO_SECRET",
        "CANARY_QUERY_SECRET",
        "CANARY_FRAGMENT"
      ]);
    }
  });

  /** Verifies longest-first redaction of apiKeys, URL-encoded and JSON-escaped variants without suffix leakage. */
  test("scrubs apiKeys longest-first across raw, URL-encoded, and JSON-escaped forms without partial suffix leaks", () => {
    const secretContext = {
      apiKeys: ["sk-short", "sk-short-extended-secret+token/1", "abc", 'quote"slash\\key']
    };
    const rawText = [
      "long=sk-short-extended-secret+token/1",
      "encoded=sk-short-extended-secret%2Btoken%2F1",
      "shortKey=abc",
      'escaped=quote\\"slash\\\\key'
    ].join(" | ");

    const scrubbedText = scrubSecrets(rawText, secretContext);
    assert.equal(scrubbedText.includes("long=[REDACTED] | encoded=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("shortKey=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("escaped=[REDACTED]"), true);
    assertNoSecretLeaked("scrubSecrets apiKeys", scrubbedText, [
      "sk-short",
      "-extended-secret",
      "%2Btoken",
      "abc",
      'quote\\"slash'
    ]);
  });

  /** Verifies auth headers of all lengths, >=4-char custom headers, baseUrl prefixes, and query/userinfo scrubbing. */
  test("scrubs auth headers of all lengths, baseUrl variants, query/userinfo secrets, and >=4-char custom headers while preserving allowlisted headers", () => {
    const secretContext = {
      headers: {
        Authorization: "Bearer header-bearer-secret-42",
        "X-Api-Key": "k9",
        "X-Tenant-Token": "tenant-secret-xyz",
        "X-Short-Header": "xy",
        "Content-Type": "application/json",
        "Anthropic-Version": "2026-10-21"
      },
      urls: ["https://proxy.private-corp.internal:8443/gateway/v1/chat/completions"]
    };
    const rawText = [
      "auth=header-bearer-secret-42",
      "shortAuth=k9",
      "tenant=tenant-secret-xyz",
      "shortCustom=xy",
      "allowlisted=application/json",
      "version=2026-10-21",
      "url=https://proxy.private-corp.internal:8443/gateway/v1",
      "host=proxy.private-corp.internal:8443",
      "hostname=proxy.private-corp.internal",
      "redir=https://user:pass999@other.test/path?api_key=querySecret77&token=tok88"
    ].join(" | ");

    const scrubbedText = scrubSecrets(rawText, secretContext);
    assert.equal(scrubbedText.includes("auth=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("shortAuth=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("tenant=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("url=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("host=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("hostname=[REDACTED]"), true);
    assert.equal(scrubbedText.includes("shortCustom=xy"), true);
    assert.equal(scrubbedText.includes("allowlisted=application/json"), true);
    assert.equal(scrubbedText.includes("version=2026-10-21"), true);
    assertNoSecretLeaked("scrubSecrets headers and urls", scrubbedText, [
      "header-bearer-secret-42",
      "k9",
      "tenant-secret-xyz",
      "proxy.private-corp.internal",
      ":8443",
      "/gateway/v1",
      "user:pass999",
      "pass999",
      "querySecret77",
      "tok88"
    ]);
  });
});
