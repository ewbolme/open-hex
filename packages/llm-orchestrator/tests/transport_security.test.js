/**
 * Offline unit tests for outbound URL security (`validateOutboundUrl`) and
 * longest-first credential/endpoint redaction (`scrubSecrets`)
 * (`design.md` §2.3.2; covers `G-3`, `INV-2`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { scrubSecrets, validateOutboundUrl } from "../dist/browser/index.js";
import { createHttpProviderAdapter } from "../dist/browser/index.js";
import { createCorrelationContext, createProviderProfile } from "./config_fixtures.js";
import { assertNoSecretLeaked } from "./test_env_helpers.js";
import { buildScrubContextFromConfig, buildScrubContextFromProfile } from "../dist/browser/security.js";
import { createRuntimeConfig } from "./config_fixtures.js";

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

/** Code Critic regressions: colliding scrub headers, redactor parser gaps, URL differentials, and static error text. */
describe("Transport security Code Critic regressions (CODE-015, CODE-016, CODE-017, CODE-074)", () => {
  /** CODE-015: Verifies colliding extraHeaders in profile and extra scrubContext redact both credential values. */
  test("redacts profile.extraHeaders secrets even when extra scrubContext collides on the same header name", async () => {
    const profile = createProviderProfile("openai_compatible", {
      apiKey: undefined,
      extraHeaders: {
        "X-Api-Key": "profile-own-live-secret-alpha",
        "X-Tenant-Token": "profile-tenant-secret-beta"
      }
    });
    const adapterResult = createHttpProviderAdapter(profile, {
      scrubContext: {
        headers: {
          "X-Api-Key": "shared-context-secret-gamma",
          "X-Tenant-Token": "shared-tenant-secret-delta"
        }
      },
      fetchFn: async () =>
        new Response(
          "err profile-own-live-secret-alpha and profile-tenant-secret-beta and shared-context-secret-gamma",
          { status: 500 }
        )
    });
    assert.equal(adapterResult.ok, true);

    const failureResult = await adapterResult.value.invokeStructured({
      correlation: createCorrelationContext(),
      archetype: "theater_branch_commander",
      model: "gpt-4o",
      staticPrefix: "STATIC",
      dynamicContext: "DYNAMIC",
      schemaName: "theater_staff_report",
      providerOutputSchema: { type: "object", properties: {}, additionalProperties: false },
      maxOutputTokens: 256,
      signal: new AbortController().signal
    });
    assert.equal(failureResult.ok, false);
    assertNoSecretLeaked("colliding extraHeaders error", failureResult.error.message, [
      "profile-own-live-secret-alpha",
      "profile-tenant-secret-beta",
      "shared-context-secret-gamma"
    ]);

    const neighborResult = scrubSecrets("safe status ok", {
      headers: { "X-Api-Key": "profile-own-live-secret-alpha" }
    });
    assert.equal(neighborResult, "safe status ok");
  });

  /** CODE-016: Verifies scrubSecrets handles IPv6 query secrets, escaped/relative URLs, HTAB auth, and uppercase hosts. */
  test("scrubs IPv6 query secrets, escaped and relative URLs, HTAB auth headers, and uppercase hostnames", () => {
    const redactionCases = [
      {
        label: "IPv6 query secret",
        rawText: "upstream http://[::1]:11434/v1?api_key=SECRET_IPV6 failed",
        context: {},
        forbidden: ["SECRET_IPV6"]
      },
      {
        label: "JSON-escaped slashes and unicode ampersand",
        rawText: '{"url":"https:\\/\\/api.example\\/cb?mode=1\\u0026api_key=SECRET_JSON_ESC"}',
        context: {},
        forbidden: ["SECRET_JSON_ESC"]
      },
      {
        label: "HTML-escaped ampersand query secret",
        rawText: "redirect https://api.example/cb?mode=1&amp;token=SECRET_HTML_AMP",
        context: {},
        forbidden: ["SECRET_HTML_AMP"]
      },
      {
        label: "relative URL query secret",
        rawText: "redirect /oauth/cb?token=REL_SECRET_9",
        context: { urls: ["/oauth/cb?token=REL_SECRET_9"] },
        forbidden: ["REL_SECRET_9"]
      },
      {
        label: "HTAB-delimited Authorization Bearer token",
        rawText: "header leaked TAB_SECRET_7",
        context: { headers: { Authorization: "Bearer\tTAB_SECRET_7" } },
        forbidden: ["TAB_SECRET_7"]
      },
      {
        label: "uppercase non-loopback hostname",
        rawText: "connection refused at API.INTERNAL.CORP during dispatch",
        context: { urls: ["https://api.internal.corp/v1"] },
        forbidden: ["API.INTERNAL.CORP"]
      }
    ];
    for (const redactionCase of redactionCases) {
      const scrubbedText = scrubSecrets(redactionCase.rawText, redactionCase.context);
      assertNoSecretLeaked(redactionCase.label, scrubbedText, redactionCase.forbidden);
    }

    const neighborText = scrubSecrets("local loopback 127.0.0.1 healthy", {
      urls: ["http://127.0.0.1:11434/v1"]
    });
    assert.equal(neighborText.includes("127.0.0.1"), true);
  });

  /** CODE-017: Verifies validateOutboundUrl rejects parser differentials and embedded control characters. */
  test("rejects WHATWG URL parser differentials and embedded control characters while accepting canonical URLs", () => {
    const differentialUrls = [
      "http:0x7f000001/://127.0.0.1",
      "http:127.1/://localhost",
      "https:@api.example.com/://x",
      "https://api.ex\tample.com/v1",
      "https://api.ex\rample.com/v1",
      "https://api.ex\nample.com/v1"
    ];
    for (const differentialUrl of differentialUrls) {
      const validationResult = validateOutboundUrl(differentialUrl);
      assert.equal(validationResult.ok, false, JSON.stringify(differentialUrl));
      assert.equal(
        validationResult.error.code,
        "TRANSPORT_SECURITY_VIOLATION",
        JSON.stringify(differentialUrl)
      );
    }

    const validLoopback = validateOutboundUrl("http://127.0.0.1:11434/v1");
    assert.equal(validLoopback.ok, true);
    const validHttps = validateOutboundUrl("https://api.example.com/v1");
    assert.equal(validHttps.ok, true);
  });

  /** CODE-074: Verifies validateOutboundUrl keeps its static error message intact on short query tokens. */
  test("preserves uncorrupted static error prose when rejected URL contains a short query token", () => {
    const shortTokenResult = validateOutboundUrl("https://api.example.com/v1?key=not");
    assert.equal(shortTokenResult.ok, false);
    assert.equal(shortTokenResult.error.code, "TRANSPORT_SECURITY_VIOLATION");
    assert.equal(shortTokenResult.error.message.includes("[REDACTED]"), false);
    assert.equal(shortTokenResult.error.message.includes("must not contain"), true);

    const canaryQueryResult = validateOutboundUrl("https://api.example.com/v1?key=CANARY_QUERY_TOKEN_74");
    assert.equal(canaryQueryResult.ok, false);
    assert.equal(canaryQueryResult.error.code, "TRANSPORT_SECURITY_VIOLATION");
    assertNoSecretLeaked("query rejection message", canaryQueryResult.error.message, [
      "CANARY_QUERY_TOKEN_74"
    ]);
  });
});

/** Repair Round 2 regression (INV-2, CODE-001): RFC 9110 OWS-trimmed wire tokens in profile and config scrub contexts. */
describe("Transport security Repair Round 2 regressions (CODE-001)", () => {
  /** CODE-001: Verifies buildScrubContextFromProfile and buildScrubContextFromConfig redact OWS-trimmed Gemini apiKey and colliding non-scheme auth headers. */
  test("redacts OWS-trimmed Gemini apiKey and colliding non-scheme auth headers while preserving non-secret text", () => {
    const geminiProfile = createProviderProfile("gemini", {
      providerId: "gemini_primary",
      apiKey: "  gem-ows-secret-98765 \t"
    });
    const collidingAuthProfile = createProviderProfile("openai_compatible", {
      providerId: "openai_colliding",
      apiKey: undefined,
      extraHeaders: {
        "x-api-key": "  hdr-ows-secret-43210  "
      }
    });
    const secondaryAuthProfile = createProviderProfile("openai_compatible", {
      providerId: "openai_secondary",
      apiKey: undefined,
      extraHeaders: {
        "x-api-key": "secondary-header-secret-55555"
      }
    });

    const geminiProfileContext = buildScrubContextFromProfile(geminiProfile);
    const collidingProfileContext = buildScrubContextFromProfile(collidingAuthProfile, {
      headers: { "x-api-key": "override-header-secret-11111" }
    });
    const combinedConfigContext = buildScrubContextFromConfig(
      createRuntimeConfig({
        providers: {
          gemini_primary: geminiProfile,
          openai_colliding: collidingAuthProfile,
          openai_secondary: secondaryAuthProfile
        },
        powerProviderMap: { britain: "gemini_primary" }
      })
    );

    const owsRedactionCases = [
      {
        label: "buildScrubContextFromProfile OWS-trimmed Gemini apiKey",
        context: geminiProfileContext,
        rawText: "upstream rejected token gem-ows-secret-98765 during dispatch",
        forbidden: ["gem-ows-secret-98765"]
      },
      {
        label: "buildScrubContextFromConfig OWS-trimmed Gemini apiKey",
        context: combinedConfigContext,
        rawText: "config diagnostic echoed gem-ows-secret-98765 without padding",
        forbidden: ["gem-ows-secret-98765"]
      },
      {
        label: "buildScrubContextFromProfile colliding OWS-trimmed x-api-key header",
        context: collidingProfileContext,
        rawText: "upstream logged hdr-ows-secret-43210 and override-header-secret-11111",
        forbidden: ["hdr-ows-secret-43210", "override-header-secret-11111"]
      },
      {
        label: "buildScrubContextFromConfig colliding OWS-trimmed x-api-key header",
        context: combinedConfigContext,
        rawText: "upstream logged hdr-ows-secret-43210 and secondary-header-secret-55555",
        forbidden: ["hdr-ows-secret-43210", "secondary-header-secret-55555"]
      }
    ];
    for (const redactionCase of owsRedactionCases) {
      const scrubbedText = scrubSecrets(redactionCase.rawText, redactionCase.context);
      assertNoSecretLeaked(redactionCase.label, scrubbedText, redactionCase.forbidden);
    }

    const neighborText = scrubSecrets("routine status healthy turn 1", combinedConfigContext);
    assert.equal(neighborText, "routine status healthy turn 1");
  });
});
