/**
 * Shared outbound URL validation (`validateOutboundUrl`) and non-regex
 * longest-first credential/endpoint redaction (`scrubSecrets`) enforcing
 * `CINV-3` (`design.md` §2.3.2, `REV-073`).
 */

import {
  ALLOWLISTED_NON_SECRET_HEADER_SET,
  AUTH_HEADER_NAME_SET,
  SECRET_QUERY_PARAM_SET
} from "./constants.js";
import {
  compareCodePoints,
  errorResult,
  isCanonicalLoopbackHostname,
  isPlainObject,
  okResult
} from "./shared_helpers.js";
import type {
  OrchestratorResult,
  ProviderProfileConfig,
  RuntimeOrchestratorConfig,
  SecretScrubContext
} from "./types.js";

/** Replacement marker substituted for every redacted credential or secret substring. */
const REDACTED_MARKER = "[REDACTED]";

/** Authentication scheme prefixes stripped when extracting raw secret tokens from auth headers. */
const AUTH_SCHEME_PREFIXES = ["bearer ", "basic ", "token "] as const;

/** Known provider endpoint suffixes stripped when collecting parent base-URL prefixes. */
const PROVIDER_ENDPOINT_SUFFIXES = ["/chat/completions", "/messages"] as const;

/** Mutable text span tracking whether a slice has already been redacted. */
interface ScrubSegment {
  readonly text: string;
  readonly redacted: boolean;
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

/** Strips a leading `Bearer`, `Basic`, or `Token` prefix if present and returns the inner token. */
function extractAuthSchemeToken(rawValue: string): string | null {
  const trimmed = rawValue.trim();
  const lowered = trimmed.toLowerCase();
  for (const prefix of AUTH_SCHEME_PREFIXES) {
    if (lowered.startsWith(prefix)) {
      const remainder = trimmed.slice(prefix.length).trim();
      return remainder.length > 0 ? remainder : null;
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
      const parentPath = stripTrailingSlashes(normalized.slice(0, normalized.length - suffix.length));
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

/** Collects secret tokens derived from a single configured or rejected URL string. */
function collectUrlSecrets(needles: Set<string>, rawUrl: string): void {
  const trimmed = rawUrl.trim();
  if (trimmed.length === 0) {
    return;
  }
  addTokenVariants(needles, trimmed);
  const withoutTrailingSlash = stripTrailingSlashes(trimmed);
  if (withoutTrailingSlash.length > 0) {
    addTokenVariants(needles, withoutTrailingSlash);
  }

  let parsedUrl: URL;
  try {
    parsedUrl = new URL(trimmed);
  } catch {
    return;
  }

  if (parsedUrl.username.length > 0) {
    addTokenVariants(needles, parsedUrl.username);
  }
  if (parsedUrl.password.length > 0) {
    addTokenVariants(needles, parsedUrl.password);
  }
  if (parsedUrl.username.length > 0 || parsedUrl.password.length > 0) {
    addTokenVariants(needles, `${parsedUrl.username}:${parsedUrl.password}`);
  }

  for (const [paramKey, paramValue] of parsedUrl.searchParams.entries()) {
    if (SECRET_QUERY_PARAM_SET.has(paramKey.toLowerCase()) && paramValue.length > 0) {
      addTokenVariants(needles, paramValue);
    }
  }

  const origin = parsedUrl.origin;
  const isLoopback = isCanonicalLoopbackHostname(parsedUrl.hostname);
  if (origin !== "null" && origin.length > 0) {
    addTokenVariants(needles, origin);
    for (const parentPath of extractParentPathPrefixes(parsedUrl.pathname)) {
      addTokenVariants(needles, `${origin}${parentPath}`);
    }
  }
  if (parsedUrl.host.length > 0 && (!isLoopback || parsedUrl.port.length > 0)) {
    addTokenVariants(needles, parsedUrl.host);
  }
  if (parsedUrl.hostname.length > 0 && !isLoopback) {
    addTokenVariants(needles, parsedUrl.hostname);
  }
}

/** Collects inline URL `userinfo` and secret query parameter values embedded directly inside `text`. */
function collectInlineUrlSecretsFromText(needles: Set<string>, text: string): void {
  let cursor = 0;
  while (cursor < text.length) {
    const schemeSeparator = text.indexOf("://", cursor);
    if (schemeSeparator < 0) {
      break;
    }
    let urlStart = schemeSeparator;
    while (urlStart > 0) {
      const code = text.charCodeAt(urlStart - 1);
      const isSchemeChar =
        (code >= 0x41 && code <= 0x5a) ||
        (code >= 0x61 && code <= 0x7a) ||
        (code >= 0x30 && code <= 0x39) ||
        code === 0x2b ||
        code === 0x2d ||
        code === 0x2e;
      if (!isSchemeChar) {
        break;
      }
      urlStart -= 1;
    }
    let urlEnd = schemeSeparator + 3;
    while (urlEnd < text.length) {
      const character = text[urlEnd]!;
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
      urlEnd += 1;
    }
    const candidateUrl = text.slice(urlStart, urlEnd);
    cursor = urlEnd;

    const authorityStart = schemeSeparator + 3 - urlStart;
    const slashIndex = candidateUrl.indexOf("/", authorityStart);
    const queryIndex = candidateUrl.indexOf("?", authorityStart);
    const hashIndex = candidateUrl.indexOf("#", authorityStart);
    let authorityEnd = candidateUrl.length;
    for (const boundary of [slashIndex, queryIndex, hashIndex]) {
      if (boundary >= 0 && boundary < authorityEnd) {
        authorityEnd = boundary;
      }
    }
    const authority = candidateUrl.slice(authorityStart, authorityEnd);
    const atSignIndex = authority.lastIndexOf("@");
    if (atSignIndex >= 0) {
      const userInfo = authority.slice(0, atSignIndex);
      if (userInfo.length > 0) {
        addTokenVariants(needles, userInfo);
        const colonIndex = userInfo.indexOf(":");
        if (colonIndex >= 0) {
          const userPart = userInfo.slice(0, colonIndex);
          const passwordPart = userInfo.slice(colonIndex + 1);
          if (userPart.length > 0) {
            addTokenVariants(needles, userPart);
          }
          if (passwordPart.length > 0) {
            addTokenVariants(needles, passwordPart);
          }
        }
      }
    }

    if (queryIndex >= 0) {
      const queryEnd = hashIndex >= 0 && hashIndex > queryIndex ? hashIndex : candidateUrl.length;
      const queryString = candidateUrl.slice(queryIndex + 1, queryEnd);
      for (const rawPair of queryString.split("&")) {
        const equalsIndex = rawPair.indexOf("=");
        if (equalsIndex <= 0) {
          continue;
        }
        const key = rawPair.slice(0, equalsIndex).toLowerCase();
        const value = rawPair.slice(equalsIndex + 1);
        if (SECRET_QUERY_PARAM_SET.has(key) && value.length > 0) {
          addTokenVariants(needles, value);
        }
      }
    }
  }
}

/** Collects all literal secret needles from `secretContext` and inline URLs in `text`. */
function collectAllSecretNeedles(text: string, secretContext: SecretScrubContext): string[] {
  const needles = new Set<string>();

  if (secretContext.apiKeys) {
    for (const rawKey of secretContext.apiKeys) {
      if (typeof rawKey === "string" && rawKey.length > 0) {
        addTokenVariants(needles, rawKey);
        const schemeToken = extractAuthSchemeToken(rawKey);
        if (schemeToken !== null) {
          addTokenVariants(needles, schemeToken);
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
        addTokenVariants(needles, headerValue);
        if (trimmed.length > 0) {
          addTokenVariants(needles, trimmed);
        }
        const schemeToken = extractAuthSchemeToken(headerValue);
        if (schemeToken !== null) {
          addTokenVariants(needles, schemeToken);
        }
      } else if (
        !ALLOWLISTED_NON_SECRET_HEADER_SET.has(loweredName) &&
        !loweredName.startsWith("x-openhex-correlation-")
      ) {
        const trimmed = headerValue.trim();
        if (trimmed.length >= 4) {
          addTokenVariants(needles, trimmed);
        }
      }
    }
  }

  if (secretContext.urls) {
    for (const rawUrl of secretContext.urls) {
      if (typeof rawUrl === "string" && rawUrl.length > 0) {
        collectUrlSecrets(needles, rawUrl);
      }
    }
  }

  collectInlineUrlSecretsFromText(needles, text);

  return [...needles].sort((left, right) => {
    if (right.length !== left.length) {
      return right.length - left.length;
    }
    return compareCodePoints(left, right);
  });
}

/** Applies literal non-regex replacement for `needle` strictly across unredacted text segments. */
function replaceNeedleAcrossSegments(
  segments: ScrubSegment[],
  needle: string
): ScrubSegment[] {
  const nextSegments: ScrubSegment[] = [];
  for (const segment of segments) {
    if (segment.redacted || segment.text.length < needle.length) {
      nextSegments.push(segment);
      continue;
    }
    let searchFrom = 0;
    let foundIndex = segment.text.indexOf(needle, searchFrom);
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
      searchFrom = foundIndex + needle.length;
      foundIndex = segment.text.indexOf(needle, searchFrom);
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

/**
 * Recursively scrubs every string leaf inside a parsed JSON value while preserving
 * object keys, numeric/boolean primitives, and JSON structural validity.
 *
 * @param value - Parsed JSON value (string, array, plain object, or primitive).
 * @param secretContext - Active secret scrubbing context.
 * @returns Deep copy with every string leaf passed through `scrubSecrets`.
 */
export function scrubJsonValueStrings<Value>(
  value: Value,
  secretContext: SecretScrubContext
): Value {
  if (typeof value === "string") {
    return scrubSecrets(value, secretContext) as Value;
  }
  if (Array.isArray(value)) {
    return value.map((item) => scrubJsonValueStrings(item, secretContext)) as Value;
  }
  if (isPlainObject(value)) {
    const scrubbedObject: Record<string, unknown> = {};
    for (const [key, entryValue] of Object.entries(value)) {
      scrubbedObject[key] = scrubJsonValueStrings(entryValue, secretContext);
    }
    return scrubbedObject as Value;
  }
  return value;
}

/**
 * Validates and canonicalizes an outbound provider endpoint URL (`design.md` §2.3.2).
 *
 * Permits strictly `https:` on non-loopback hosts and `http:` strictly on canonical
 * `127.0.0.1`, `[::1]`, or `localhost`, normalizes trailing slashes, and rejects any
 * other scheme, URL `userinfo`, query string, or fragment without reflecting secrets.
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
  const trimmed = rawUrl.trim();
  if (trimmed.includes("?") || trimmed.includes("#")) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      scrubSecrets(
        "Outbound URL must not contain query parameters or fragments.",
        { urls: [trimmed] }
      ),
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

  const schemeSeparator = trimmed.indexOf("://");
  if (schemeSeparator < 0) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Outbound URL must include an explicit http or https scheme.",
      false
    );
  }
  const slashAfterAuthority = trimmed.indexOf("/", schemeSeparator + 3);
  const rawAuthority =
    slashAfterAuthority >= 0
      ? trimmed.slice(schemeSeparator + 3, slashAfterAuthority)
      : trimmed.slice(schemeSeparator + 3);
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
  if (parsedUrl.protocol === "https:") {
    // HTTPS is permitted for both remote and loopback endpoints.
  } else if (parsedUrl.protocol === "http:") {
    const rawHostLower = rawAuthority.toLowerCase();
    const rawHostWithoutPort = rawHostLower.startsWith("[")
      ? rawHostLower.slice(0, rawHostLower.indexOf("]") + 1)
      : rawHostLower.split(":")[0] ?? "";
    const isLiterallyCanonicalLoopback =
      rawHostWithoutPort === "127.0.0.1" ||
      rawHostWithoutPort === "[::1]" ||
      rawHostWithoutPort === "localhost";
    if (!isLoopback || !isLiterallyCanonicalLoopback) {
      return errorResult(
        "TRANSPORT_SECURITY_VIOLATION",
        "Plaintext HTTP is permitted only on canonical loopback hosts (127.0.0.1, [::1], localhost).",
        false
      );
    }
  } else {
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

/** Builds a combined `SecretScrubContext` from a provider profile and optional extra context. */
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

/** Builds a combined `SecretScrubContext` across every provider declared in `config`. */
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
    if (profile.extraHeaders) {
      for (const [headerName, headerValue] of Object.entries(profile.extraHeaders)) {
        const loweredName = headerName.toLowerCase();
        if (AUTH_HEADER_NAME_SET.has(loweredName)) {
          apiKeys.push(headerValue);
          headers[headerName] = headerValue;
        } else if (
          !ALLOWLISTED_NON_SECRET_HEADER_SET.has(loweredName) &&
          !loweredName.startsWith("x-openhex-correlation-")
        ) {
          const trimmedValue = headerValue.trim();
          if (trimmedValue.length >= 4) {
            apiKeys.push(trimmedValue);
          }
          headers[headerName] = headerValue;
        }
      }
    }
  }

  return { apiKeys, headers, urls };
}
