/**
 * Shared outbound URL validation (`validateOutboundUrl`) and non-regex
 * longest-first credential/endpoint redaction (`scrubSecrets`) enforcing
 * `CINV-3` (`design.md` §2.3.2, `REV-073`).
 */

import {
  ALLOWLISTED_NON_SECRET_HEADER_SET,
  AUTH_HEADER_NAME_SET,
  SECRET_QUERY_PARAMETER_SET
} from "./constants.js";
import {
  compareCodePoints,
  errorResult,
  isCanonicalLoopbackHostname,
  isPlainObject,
  okResult,
  toAsciiLowerCase
} from "./shared_helpers.js";
import type {
  OrchestratorResult,
  ProviderProfileConfig,
  RuntimeOrchestratorConfig,
  SecretScrubContext
} from "./types.js";

/** Replacement marker substituted for every redacted credential or secret substring. */
const REDACTED_MARKER = "[REDACTED]";

/** Authentication scheme names stripped when extracting raw secret tokens from auth headers. */
const AUTH_SCHEME_NAMES = ["bearer", "basic", "token"] as const;

/** Known provider endpoint suffixes stripped when collecting parent base-URL prefixes. */
const PROVIDER_ENDPOINT_SUFFIXES = ["/chat/completions", "/messages"] as const;

/** Dummy origin used strictly to parse relative URL paths without exposing the dummy host. */
const RELATIVE_URL_FALLBACK_ORIGIN = "https://openhex-relative-fallback.invalid";

/** Upper bound on inline URL candidates extracted from a single text string (`CODE-075`). */
const MAX_INLINE_URL_CANDIDATES = 256;

/** Mutable text span tracking whether a slice has already been redacted. */
interface ScrubSegment {
  readonly text: string;
  readonly redacted: boolean;
}

/** Literal secret needle paired with whether matching should ignore ASCII letter case. */
interface ScrubNeedle {
  readonly value: string;
  readonly caseInsensitive: boolean;
}

/**
 * Reports whether `text` contains any ASCII control character (`0x00..=0x1f` or `0x7f`).
 *
 * Rejects horizontal tab (`HTAB`, `0x09`) alongside all other C0 controls and `DEL` (`0x7f`),
 * unlike `isValidHttpHeaderValue` which permits `HTAB` per RFC 9110 header-value rules.
 *
 * @param text - Candidate URL, model identifier, or path string to inspect.
 * @returns `true` when any UTF-16 code unit in `text` falls in `0x00..=0x1f` or equals `0x7f`.
 */
export function containsAsciiControlCharacter(text: string): boolean {
  for (let i = 0; i < text.length; i += 1) {
    const charCode = text.charCodeAt(i);
    if (charCode <= 0x1f || charCode === 0x7f) {
      return true;
    }
  }
  return false;
}

/** Reports whether `charCode` is permitted inside an RFC 3986 URL scheme name. */
function isUrlSchemeCharCode(charCode: number): boolean {
  return (
    (charCode >= 0x41 && charCode <= 0x5a) ||
    (charCode >= 0x61 && charCode <= 0x7a) ||
    (charCode >= 0x30 && charCode <= 0x39) ||
    charCode === 0x2b ||
    charCode === 0x2d ||
    charCode === 0x2e
  );
}

/**
 * Extracts the raw authority component immediately following an anchored `<scheme>://`
 * prefix, terminating at the earliest `/`, `\`, `?`, or `#` delimiter.
 *
 * @param rawUrl - Candidate absolute URL string.
 * @returns Raw authority substring, or `null` when `rawUrl` lacks an anchored `<scheme>://`.
 */
export function extractRawUrlAuthority(rawUrl: string): string | null {
  const schemeSeparator = rawUrl.indexOf("://");
  if (schemeSeparator <= 0) {
    return null;
  }
  const firstCharCode = rawUrl.charCodeAt(0);
  const startsWithAsciiLetter =
    (firstCharCode >= 0x41 && firstCharCode <= 0x5a) ||
    (firstCharCode >= 0x61 && firstCharCode <= 0x7a);
  if (!startsWithAsciiLetter) {
    return null;
  }
  for (let i = 1; i < schemeSeparator; i += 1) {
    if (!isUrlSchemeCharCode(rawUrl.charCodeAt(i))) {
      return null;
    }
  }
  const authorityStart = schemeSeparator + 3;
  let authorityEnd = rawUrl.length;
  for (let i = authorityStart; i < rawUrl.length; i += 1) {
    const character = rawUrl[i]!;
    if (character === "/" || character === "\\" || character === "?" || character === "#") {
      authorityEnd = i;
      break;
    }
  }
  return rawUrl.slice(authorityStart, authorityEnd);
}

/**
 * Reports whether a lowercase non-auth HTTP header name is treated as a potentially
 * secret custom header (`>= 4` trimmed characters redacted during secret scrubbing).
 *
 * @param loweredHeaderName - Lowercase HTTP header name.
 * @returns `true` when the header is neither allowlisted nor an Open-Hex correlation header.
 */
export function isSensitiveCustomHeader(loweredHeaderName: string): boolean {
  return (
    !ALLOWLISTED_NON_SECRET_HEADER_SET.has(loweredHeaderName) &&
    !loweredHeaderName.startsWith("x-openhex-correlation-")
  );
}

/** Adds `rawToken` plus URL-encoded, URL-decoded, and JSON-escaped variants to `needles`. */
function addTokenVariants(needles: Set<string>, rawToken: string): void {
  if (rawToken.length === 0) {
    return;
  }
  needles.add(rawToken);
  const encoded = encodeURIComponent(rawToken);
  if (encoded.length > 0 && encoded !== rawToken) {
    needles.add(encoded);
  }
  if (rawToken.includes("%")) {
    try {
      const decoded = decodeURIComponent(rawToken);
      if (decoded.length > 0 && decoded !== rawToken) {
        needles.add(decoded);
      }
    } catch {
      // Ignore malformed percent-escape sequences inside untrusted token strings.
    }
  }
  const jsonEscaped = JSON.stringify(rawToken).slice(1, -1);
  if (jsonEscaped.length > 0 && jsonEscaped !== rawToken) {
    needles.add(jsonEscaped);
  }
}

/** Strips a leading `Bearer`, `Basic`, or `Token` prefix followed by space or HTAB. */
function extractAuthSchemeToken(rawValue: string): string | null {
  const trimmed = rawValue.trim();
  const lowered = toAsciiLowerCase(trimmed);
  for (const schemeName of AUTH_SCHEME_NAMES) {
    if (lowered.startsWith(schemeName) && trimmed.length > schemeName.length) {
      const delimiterCode = trimmed.charCodeAt(schemeName.length);
      if (delimiterCode === 0x20 || delimiterCode === 0x09) {
        const remainder = trimmed.slice(schemeName.length + 1).trim();
        return remainder.length > 0 ? remainder : null;
      }
    }
  }
  return null;
}

/** Strips trailing slashes from a URL pathname while keeping non-empty path segments intact. */
function stripTrailingSlashes(pathname: string): string {
  let end = pathname.length;
  while (end > 0 && pathname.charCodeAt(end - 1) === 0x2f) {
    end -= 1;
  }
  return pathname.slice(0, end);
}

/** Computes endpoint-stripped parent path prefixes (removing `/chat/completions`, `/messages`, `/models/...`). */
function extractParentPathPrefixes(pathname: string): string[] {
  const normalized = stripTrailingSlashes(pathname);
  const prefixes: string[] = [];
  if (normalized.length > 0) {
    prefixes.push(normalized);
  }
  for (const suffix of PROVIDER_ENDPOINT_SUFFIXES) {
    if (normalized.endsWith(suffix)) {
      const parentPath = stripTrailingSlashes(
        normalized.slice(0, normalized.length - suffix.length)
      );
      if (parentPath.length > 0) {
        prefixes.push(parentPath);
      }
    }
  }
  const modelsIndex = normalized.indexOf("/models/");
  if (modelsIndex >= 0) {
    const parentPath = stripTrailingSlashes(normalized.slice(0, modelsIndex));
    if (parentPath.length > 0) {
      prefixes.push(parentPath);
    }
  }
  return prefixes;
}

/** Splits a raw query string on `&`, case-insensitive `&amp;`, and case-insensitive `\u0026`. */
function splitQueryParameters(queryString: string): string[] {
  const pairs: string[] = [];
  let segmentStart = 0;
  let cursor = 0;

  while (cursor < queryString.length) {
    const charCode = queryString.charCodeAt(cursor);
    if (charCode === 0x26) {
      pairs.push(queryString.slice(segmentStart, cursor));
      const maybeHtmlAmp = toAsciiLowerCase(queryString.slice(cursor, cursor + 5));
      cursor += maybeHtmlAmp === "&amp;" ? 5 : 1;
      segmentStart = cursor;
      continue;
    }
    if (charCode === 0x5c) {
      const maybeUnicodeAmp = toAsciiLowerCase(queryString.slice(cursor, cursor + 6));
      if (maybeUnicodeAmp === "\\u0026") {
        pairs.push(queryString.slice(segmentStart, cursor));
        cursor += 6;
        segmentStart = cursor;
        continue;
      }
    }
    cursor += 1;
  }

  if (segmentStart < queryString.length) {
    pairs.push(queryString.slice(segmentStart));
  }
  return pairs;
}

/** Extracts secret query parameter values directly from a raw URL string preserving literal `+`. */
function extractRawQuerySecrets(rawUrl: string, exactNeedles: Set<string>): void {
  const queryIndex = rawUrl.indexOf("?");
  if (queryIndex < 0) {
    return;
  }
  const hashIndex = rawUrl.indexOf("#", queryIndex + 1);
  const queryString =
    hashIndex >= 0 ? rawUrl.slice(queryIndex + 1, hashIndex) : rawUrl.slice(queryIndex + 1);
  for (const rawPair of splitQueryParameters(queryString)) {
    const equalsIndex = rawPair.indexOf("=");
    if (equalsIndex <= 0) {
      continue;
    }
    const parameterName = rawPair.slice(0, equalsIndex).toLowerCase();
    const parameterValue = rawPair.slice(equalsIndex + 1);
    if (SECRET_QUERY_PARAMETER_SET.has(parameterName) && parameterValue.length > 0) {
      addTokenVariants(exactNeedles, parameterValue);
    }
  }
}

/** Extracts raw `userinfo` credentials from a URL authority when `new URL(...)` fails. */
function extractRawAuthorityUserinfo(rawUrl: string, exactNeedles: Set<string>): void {
  const authority = extractRawUrlAuthority(rawUrl);
  if (authority === null) {
    return;
  }
  const atSignIndex = authority.lastIndexOf("@");
  if (atSignIndex < 0) {
    return;
  }
  const userInfo = authority.slice(0, atSignIndex);
  if (userInfo.length === 0) {
    return;
  }
  addTokenVariants(exactNeedles, userInfo);
  const colonIndex = userInfo.indexOf(":");
  if (colonIndex >= 0) {
    const userPart = userInfo.slice(0, colonIndex);
    const passwordPart = userInfo.slice(colonIndex + 1);
    if (userPart.length > 0) {
      addTokenVariants(exactNeedles, userPart);
    }
    if (passwordPart.length > 0) {
      addTokenVariants(exactNeedles, passwordPart);
    }
  }
}

/** Extracts parsed `userinfo` and secret query parameters from a valid WHATWG `URL`. */
function collectParsedUrlCredentials(parsedUrl: URL, exactNeedles: Set<string>): void {
  if (parsedUrl.username.length > 0) {
    addTokenVariants(exactNeedles, parsedUrl.username);
  }
  if (parsedUrl.password.length > 0) {
    addTokenVariants(exactNeedles, parsedUrl.password);
  }
  if (parsedUrl.username.length > 0 || parsedUrl.password.length > 0) {
    addTokenVariants(exactNeedles, `${parsedUrl.username}:${parsedUrl.password}`);
  }
  for (const [parameterName, parameterValue] of parsedUrl.searchParams.entries()) {
    if (SECRET_QUERY_PARAMETER_SET.has(parameterName.toLowerCase()) && parameterValue.length > 0) {
      addTokenVariants(exactNeedles, parameterValue);
    }
  }
}

/** Collects secret tokens derived from a single configured, relative, or rejected URL string. */
function collectUrlSecrets(
  exactNeedles: Set<string>,
  caseInsensitiveNeedles: Set<string>,
  rawUrl: string
): void {
  const trimmed = rawUrl.trim();
  if (trimmed.length === 0) {
    return;
  }
  addTokenVariants(exactNeedles, trimmed);
  const withoutTrailingSlash = stripTrailingSlashes(trimmed);
  if (withoutTrailingSlash.length > 0) {
    addTokenVariants(exactNeedles, withoutTrailingSlash);
  }
  extractRawQuerySecrets(trimmed, exactNeedles);

  let parsedUrl: URL;
  try {
    parsedUrl = new URL(trimmed);
  } catch {
    try {
      const relativeUrl = new URL(trimmed, RELATIVE_URL_FALLBACK_ORIGIN);
      collectParsedUrlCredentials(relativeUrl, exactNeedles);
    } catch {
      extractRawAuthorityUserinfo(trimmed, exactNeedles);
    }
    return;
  }

  collectParsedUrlCredentials(parsedUrl, exactNeedles);

  const origin = parsedUrl.origin;
  const isLoopback = isCanonicalLoopbackHostname(parsedUrl.hostname);
  if (origin !== "null" && origin.length > 0) {
    addTokenVariants(exactNeedles, origin);
    if (!isLoopback) {
      caseInsensitiveNeedles.add(origin);
    }
    for (const parentPath of extractParentPathPrefixes(parsedUrl.pathname)) {
      const originWithParent = `${origin}${parentPath}`;
      addTokenVariants(exactNeedles, originWithParent);
      if (!isLoopback) {
        caseInsensitiveNeedles.add(originWithParent);
      }
    }
  }
  if (parsedUrl.host.length > 0 && (!isLoopback || parsedUrl.port.length > 0)) {
    addTokenVariants(exactNeedles, parsedUrl.host);
    if (!isLoopback) {
      caseInsensitiveNeedles.add(parsedUrl.host);
    }
  }
  if (parsedUrl.hostname.length > 0 && !isLoopback) {
    addTokenVariants(exactNeedles, parsedUrl.hostname);
    caseInsensitiveNeedles.add(parsedUrl.hostname);
  }
}

/** Scans one text variant for inline `<scheme>://` URLs while preserving IPv6 `[...]` authorities. */
function scanTextForInlineUrlSecrets(exactNeedles: Set<string>, text: string): void {
  let cursor = 0;
  let candidateCount = 0;
  while (cursor < text.length && candidateCount < MAX_INLINE_URL_CANDIDATES) {
    const schemeSeparator = text.indexOf("://", cursor);
    if (schemeSeparator < 0) {
      break;
    }
    let urlStart = schemeSeparator;
    while (urlStart > 0 && isUrlSchemeCharCode(text.charCodeAt(urlStart - 1))) {
      urlStart -= 1;
    }
    let urlEnd = schemeSeparator + 3;
    let inAuthority = true;
    let ipv6BracketDepth = 0;
    while (urlEnd < text.length) {
      const character = text[urlEnd]!;
      if (inAuthority && character === "[") {
        ipv6BracketDepth += 1;
        urlEnd += 1;
        continue;
      }
      if (inAuthority && character === "]" && ipv6BracketDepth > 0) {
        ipv6BracketDepth -= 1;
        urlEnd += 1;
        continue;
      }
      if (
        character <= " " ||
        character === '"' ||
        character === "'" ||
        character === "<" ||
        character === ">" ||
        character === ")" ||
        character === "]" ||
        character === "}" ||
        character === "," ||
        character === "|"
      ) {
        break;
      }
      if (character === "/" || character === "?" || character === "#") {
        inAuthority = false;
      }
      urlEnd += 1;
    }

    const candidateUrl = text.slice(urlStart, urlEnd);
    cursor = urlEnd;
    candidateCount += 1;

    extractRawQuerySecrets(candidateUrl, exactNeedles);
    try {
      const parsedCandidate = new URL(candidateUrl);
      collectParsedUrlCredentials(parsedCandidate, exactNeedles);
    } catch {
      extractRawAuthorityUserinfo(candidateUrl, exactNeedles);
    }
  }
}

/** Collects inline URL `userinfo` and secret query parameters from raw and JSON-unescaped text. */
function collectInlineUrlSecretsFromText(exactNeedles: Set<string>, text: string): void {
  scanTextForInlineUrlSecrets(exactNeedles, text);
  if (text.includes("\\/")) {
    scanTextForInlineUrlSecrets(exactNeedles, text.replaceAll("\\/", "/"));
  }
}

/** Extracts credential values from `headers` into `apiKeys` so header merges never drop secrets. */
function extractHeaderCredentialsIntoApiKeys(
  headers: Readonly<Record<string, string>> | undefined,
  apiKeys: string[]
): void {
  if (!headers) {
    return;
  }
  for (const [headerName, headerValue] of Object.entries(headers)) {
    if (typeof headerValue !== "string" || headerValue.length === 0) {
      continue;
    }
    const loweredName = headerName.toLowerCase();
    if (AUTH_HEADER_NAME_SET.has(loweredName)) {
      apiKeys.push(headerValue);
      const trimmedValue = headerValue.trim();
      if (trimmedValue.length > 0 && trimmedValue !== headerValue) {
        apiKeys.push(trimmedValue);
      }
    } else if (isSensitiveCustomHeader(loweredName)) {
      const trimmedValue = headerValue.trim();
      if (trimmedValue.length >= 4) {
        apiKeys.push(trimmedValue);
      }
    }
  }
}

/** Collects all literal secret needles from `secretContext` and inline URLs in `text`. */
function collectAllSecretNeedles(text: string, secretContext: SecretScrubContext): ScrubNeedle[] {
  const exactNeedles = new Set<string>();
  const caseInsensitiveNeedles = new Set<string>();

  if (secretContext.apiKeys) {
    for (const rawKey of secretContext.apiKeys) {
      if (typeof rawKey === "string" && rawKey.length > 0) {
        addTokenVariants(exactNeedles, rawKey);
        const schemeToken = extractAuthSchemeToken(rawKey);
        if (schemeToken !== null) {
          addTokenVariants(exactNeedles, schemeToken);
        }
        const trimmed = rawKey.trim();
        if (trimmed.length > 0 && trimmed !== rawKey) {
          addTokenVariants(exactNeedles, trimmed);
          const trimmedSchemeToken = extractAuthSchemeToken(trimmed);
          if (trimmedSchemeToken !== null) {
            addTokenVariants(exactNeedles, trimmedSchemeToken);
          }
        }
      }
    }
  }

  if (secretContext.headers) {
    for (const [headerName, headerValue] of Object.entries(secretContext.headers)) {
      if (typeof headerValue !== "string" || headerValue.length === 0) {
        continue;
      }
      const loweredName = headerName.toLowerCase();
      if (AUTH_HEADER_NAME_SET.has(loweredName)) {
        const trimmed = headerValue.trim();
        addTokenVariants(exactNeedles, headerValue);
        if (trimmed.length > 0) {
          addTokenVariants(exactNeedles, trimmed);
        }
        const schemeToken = extractAuthSchemeToken(headerValue);
        if (schemeToken !== null) {
          addTokenVariants(exactNeedles, schemeToken);
        }
      } else if (isSensitiveCustomHeader(loweredName)) {
        const trimmed = headerValue.trim();
        if (trimmed.length >= 4) {
          addTokenVariants(exactNeedles, trimmed);
        }
      }
    }
  }

  if (secretContext.urls) {
    for (const rawUrl of secretContext.urls) {
      if (typeof rawUrl === "string" && rawUrl.length > 0) {
        collectUrlSecrets(exactNeedles, caseInsensitiveNeedles, rawUrl);
      }
    }
  }

  collectInlineUrlSecretsFromText(exactNeedles, text);

  const loweredInsensitiveSet = new Set<string>();
  const combinedNeedles: ScrubNeedle[] = [];
  for (const insensitiveValue of caseInsensitiveNeedles) {
    const lowered = toAsciiLowerCase(insensitiveValue);
    if (lowered.length > 0 && !loweredInsensitiveSet.has(lowered)) {
      loweredInsensitiveSet.add(lowered);
      combinedNeedles.push({ value: lowered, caseInsensitive: true });
    }
  }
  for (const exactValue of exactNeedles) {
    if (!loweredInsensitiveSet.has(toAsciiLowerCase(exactValue))) {
      combinedNeedles.push({ value: exactValue, caseInsensitive: false });
    }
  }

  return combinedNeedles.sort((left, right) => {
    if (right.value.length !== left.value.length) {
      return right.value.length - left.value.length;
    }
    return compareCodePoints(left.value, right.value);
  });
}

/** Applies literal non-regex replacement for `needle` strictly across unredacted text segments. */
function replaceNeedleAcrossSegments(
  segments: ScrubSegment[],
  needle: ScrubNeedle
): ScrubSegment[] {
  const nextSegments: ScrubSegment[] = [];
  for (const segment of segments) {
    if (segment.redacted || segment.text.length < needle.value.length) {
      nextSegments.push(segment);
      continue;
    }
    const searchableText = needle.caseInsensitive
      ? toAsciiLowerCase(segment.text)
      : segment.text;
    let searchFrom = 0;
    let foundIndex = searchableText.indexOf(needle.value, searchFrom);
    if (foundIndex < 0) {
      nextSegments.push(segment);
      continue;
    }
    while (foundIndex >= 0) {
      if (foundIndex > searchFrom) {
        nextSegments.push({
          text: segment.text.slice(searchFrom, foundIndex),
          redacted: false
        });
      }
      nextSegments.push({ text: REDACTED_MARKER, redacted: true });
      searchFrom = foundIndex + needle.value.length;
      foundIndex = searchableText.indexOf(needle.value, searchFrom);
    }
    if (searchFrom < segment.text.length) {
      nextSegments.push({ text: segment.text.slice(searchFrom), redacted: false });
    }
  }
  return nextSegments;
}

/**
 * Redacts configured credentials, provider endpoints, auth headers, non-allowlisted custom
 * headers (`>= 4` chars), and inline URL userinfo/query secrets longest-first into `"[REDACTED]"`.
 *
 * Uses literal non-regex segment scanning (`REV-073`) so regex metacharacters never throw
 * and already-emitted `"[REDACTED]"` markers are never corrupted by short secrets.
 *
 * @param text - Candidate text to scrub before logging, error formatting, or dispatch storage.
 * @param secretContext - Credentials, headers, and URLs active for the current call or session.
 * @returns Scrubbed string with all matching secret variants replaced by `"[REDACTED]"`.
 */
export function scrubSecrets(text: string, secretContext: SecretScrubContext): string {
  if (typeof text !== "string" || text.length === 0) {
    return "";
  }
  const safeContext: SecretScrubContext = secretContext ?? {};
  const sortedNeedles = collectAllSecretNeedles(text, safeContext);
  if (sortedNeedles.length === 0) {
    return text;
  }

  let segments: ScrubSegment[] = [{ text, redacted: false }];
  for (const needle of sortedNeedles) {
    segments = replaceNeedleAcrossSegments(segments, needle);
  }
  return segments.map((segment) => segment.text).join("");
}

/** Cycle-safe internal implementation of `scrubJsonValueStrings`. */
function scrubJsonValueStringsInternal<Value>(
  value: Value,
  secretContext: SecretScrubContext,
  seenObjects: WeakMap<object, unknown>
): Value {
  if (typeof value === "string") {
    return scrubSecrets(value, secretContext) as Value;
  }
  if (Array.isArray(value)) {
    const existing = seenObjects.get(value);
    if (existing !== undefined) {
      return existing as Value;
    }
    const scrubbedArray: unknown[] = [];
    seenObjects.set(value, scrubbedArray);
    for (const item of value) {
      scrubbedArray.push(scrubJsonValueStringsInternal(item, secretContext, seenObjects));
    }
    return scrubbedArray as Value;
  }
  if (isPlainObject(value)) {
    const existing = seenObjects.get(value);
    if (existing !== undefined) {
      return existing as Value;
    }
    const scrubbedObject: Record<string, unknown> = {};
    seenObjects.set(value, scrubbedObject);
    for (const [key, entryValue] of Object.entries(value)) {
      scrubbedObject[key] = scrubJsonValueStringsInternal(entryValue, secretContext, seenObjects);
    }
    return scrubbedObject as Value;
  }
  return value;
}

/**
 * Recursively scrubs every string leaf inside a parsed JSON value while preserving
 * object keys, numeric/boolean primitives, and cycle safety via a `WeakMap` guard.
 *
 * @param value - Parsed JSON value (string, array, plain object, or primitive).
 * @param secretContext - Active secret scrubbing context.
 * @returns Deep copy with every string leaf passed through `scrubSecrets`.
 */
export function scrubJsonValueStrings<Value>(
  value: Value,
  secretContext: SecretScrubContext
): Value {
  return scrubJsonValueStringsInternal(value, secretContext, new WeakMap<object, unknown>());
}

/**
 * Validates and canonicalizes an outbound provider endpoint URL (`design.md` §2.3.2).
 *
 * Rejects ASCII control characters up front, requires an explicit `http://` or `https://`
 * scheme prefix, permits `http:` strictly on canonical `127.0.0.1`, `[::1]`, or `localhost`,
 * normalizes trailing slashes, and rejects userinfo, queries, and fragments without reflecting
 * any input characters in returned error messages.
 *
 * @param rawUrl - Candidate provider `baseUrl` or proxy `targetUrl`.
 * @returns Canonical URL and loopback classification, or `TRANSPORT_SECURITY_VIOLATION`.
 */
export function validateOutboundUrl(
  rawUrl: string
): OrchestratorResult<{ readonly canonicalUrl: string; readonly isLoopback: boolean }> {
  if (typeof rawUrl !== "string" || rawUrl.trim().length === 0) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL must be a non-empty string.",
      false
    );
  }
  if (containsAsciiControlCharacter(rawUrl)) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL must not contain ASCII control characters.",
      false
    );
  }
  const trimmed = rawUrl.trim();
  if (trimmed.includes("?") || trimmed.includes("#")) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL must not contain query parameters or fragments.",
      false
    );
  }

  const loweredUrl = toAsciiLowerCase(trimmed);
  if (!loweredUrl.startsWith("http://") && !loweredUrl.startsWith("https://")) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL scheme is forbidden; only https and loopback http are permitted.",
      false
    );
  }

  const rawAuthority = extractRawUrlAuthority(trimmed);
  if (rawAuthority === null || rawAuthority.length === 0) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL must include a valid host authority.",
      false
    );
  }

  let parsedUrl: URL;
  try {
    parsedUrl = new URL(trimmed);
  } catch {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL could not be parsed as a valid absolute URL.",
      false
    );
  }

  if (
    parsedUrl.username.length > 0 ||
    parsedUrl.password.length > 0 ||
    rawAuthority.includes("@")
  ) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL must not contain embedded userinfo credentials.",
      false
    );
  }
  if (parsedUrl.search.length > 0 || parsedUrl.hash.length > 0) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL must not contain query parameters or fragments.",
      false
    );
  }

  const isLoopback = isCanonicalLoopbackHostname(parsedUrl.hostname);
  if (parsedUrl.protocol === "http:") {
    const rawHostLower = toAsciiLowerCase(rawAuthority);
    const rawHostWithoutPort = rawHostLower.startsWith("[")
      ? rawHostLower.slice(0, rawHostLower.indexOf("]") + 1)
      : rawHostLower.split(":")[0] ?? "";
    if (!isLoopback || !isCanonicalLoopbackHostname(rawHostWithoutPort)) {
      return errorResult(
        "TRANSPORT_SECURITY_VIOLATION",
        "Plaintext HTTP is permitted only on canonical loopback hosts (127.0.0.1, [::1], localhost).",
        false
      );
    }
  } else if (parsedUrl.protocol !== "https:") {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL scheme is forbidden; only https and loopback http are permitted.",
      false
    );
  }

  const normalizedPath = stripTrailingSlashes(parsedUrl.pathname);
  const canonicalUrl = `${parsedUrl.origin}${normalizedPath}`;
  return okResult({ canonicalUrl, isLoopback });
}

/**
 * Builds a combined `SecretScrubContext` from one provider profile and an optional
 * shared context without dropping colliding `profile.extraHeaders` credentials.
 *
 * @param profile - Active provider profile whose credentials and endpoint must be redacted.
 * @param extraContext - Optional caller-supplied scrub context merged alongside `profile`.
 * @returns Combined `SecretScrubContext` preserving credentials from both sources.
 */
export function buildScrubContextFromProfile(
  profile: ProviderProfileConfig,
  extraContext?: SecretScrubContext
): SecretScrubContext {
  const apiKeys: string[] = [];
  if (profile.apiKey) {
    apiKeys.push(profile.apiKey);
  }
  if (extraContext?.apiKeys) {
    apiKeys.push(...extraContext.apiKeys);
  }
  extractHeaderCredentialsIntoApiKeys(profile.extraHeaders, apiKeys);
  extractHeaderCredentialsIntoApiKeys(extraContext?.headers, apiKeys);

  const headers: Record<string, string> = {
    ...(profile.extraHeaders ?? {}),
    ...(extraContext?.headers ?? {})
  };

  const urls: string[] = [];
  if (profile.baseUrl) {
    urls.push(profile.baseUrl);
  }
  if (extraContext?.urls) {
    urls.push(...extraContext.urls);
  }

  return { apiKeys, headers, urls };
}

/**
 * Builds a combined `SecretScrubContext` across every provider declared in `config`.
 *
 * @param config - Validated runtime orchestrator configuration.
 * @returns Aggregated `SecretScrubContext` covering every provider's keys, headers, and URLs.
 */
export function buildScrubContextFromConfig(
  config: RuntimeOrchestratorConfig
): SecretScrubContext {
  const apiKeys: string[] = [];
  const headers: Record<string, string> = {};
  const urls: string[] = [];

  for (const profile of Object.values(config.providers)) {
    if (profile.apiKey) {
      apiKeys.push(profile.apiKey);
    }
    if (profile.baseUrl) {
      urls.push(profile.baseUrl);
    }
    extractHeaderCredentialsIntoApiKeys(profile.extraHeaders, apiKeys);
    if (profile.extraHeaders) {
      for (const [headerName, headerValue] of Object.entries(profile.extraHeaders)) {
        const loweredName = headerName.toLowerCase();
        if (AUTH_HEADER_NAME_SET.has(loweredName) || isSensitiveCustomHeader(loweredName)) {
          headers[headerName] = headerValue;
        }
      }
    }
  }

  return { apiKeys, headers, urls };
}
