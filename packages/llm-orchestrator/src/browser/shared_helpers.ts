/**
 * Shared pure browser-safe helper utilities for result construction, validation,
 * deterministic UTF-8 sizing, base64 encoding, and non-reflecting JSON parsing.
 */

import type { FowErrorCode, ValidationError } from "@open-hex/protocol-types";
import type {
  OrchestratorError,
  OrchestratorErrorCode,
  OrchestratorResult
} from "./types.js";

/** Reusable UTF-8 text encoder shared across browser-safe modules. */
const UTF8_ENCODER = new TextEncoder();

/** Standard RFC 4648 base64 alphabet used for browser-safe encoding without `Buffer`. */
const BASE64_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/** RFC 9110 HTTP token header-name pattern. */
const HTTP_HEADER_NAME_PATTERN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;

/** Lowercase 16-character hexadecimal match seed pattern. */
const MATCH_SEED_HEX_PATTERN = /^[0-9a-f]{16}$/;

/** Lowercase 64-character hexadecimal SHA-256 digest pattern. */
const DIGEST_HEX_PATTERN = /^[0-9a-f]{64}$/;

/** Wraps a value in a successful `OrchestratorResult`. */
export function okResult<Value>(value: Value): OrchestratorResult<Value> {
  return { ok: true, value };
}

/** Builds a structured non-secret `OrchestratorError` object. */
export function createOrchestratorError(
  code: OrchestratorErrorCode,
  message: string,
  retryable: boolean,
  extras?: {
    readonly retryAfterMs?: number;
    readonly causeCode?: string;
    readonly validationError?: ValidationError;
    readonly fowErrorCode?: FowErrorCode;
  }
): OrchestratorError {
  return {
    code,
    message,
    retryable,
    ...(extras?.retryAfterMs !== undefined ? { retryAfterMs: extras.retryAfterMs } : {}),
    ...(extras?.causeCode !== undefined ? { causeCode: extras.causeCode } : {}),
    ...(extras?.validationError !== undefined
      ? { validationError: extras.validationError }
      : {}),
    ...(extras?.fowErrorCode !== undefined ? { fowErrorCode: extras.fowErrorCode } : {})
  };
}

/** Wraps an `OrchestratorError` in a failed `OrchestratorResult`. */
export function errorResult<Value = never>(
  code: OrchestratorErrorCode,
  message: string,
  retryable: boolean,
  extras?: {
    readonly retryAfterMs?: number;
    readonly causeCode?: string;
    readonly validationError?: ValidationError;
    readonly fowErrorCode?: FowErrorCode;
  }
): OrchestratorResult<Value> {
  return { ok: false, error: createOrchestratorError(code, message, retryable, extras) };
}

/** Reports whether `candidate` is a non-null plain object (excluding arrays and built-in instances). */
export function isPlainObject(candidate: unknown): candidate is Record<string, unknown> {
  if (typeof candidate !== "object" || candidate === null || Array.isArray(candidate)) {
    return false;
  }
  const prototype = Object.getPrototypeOf(candidate);
  return prototype === Object.prototype || prototype === null;
}

/** Compares two strings strictly in UTF-16 code-point order. */
export function compareCodePoints(left: string, right: string): number {
  if (left < right) {
    return -1;
  }
  if (left > right) {
    return 1;
  }
  return 0;
}

/** Reports whether `candidate` is a safe integer within `[minimum, maximum]`. */
export function isSafeIntegerInRange(
  candidate: unknown,
  minimum: number,
  maximum: number
): candidate is number {
  return (
    typeof candidate === "number" &&
    Number.isSafeInteger(candidate) &&
    candidate >= minimum &&
    candidate <= maximum
  );
}

/** Reports whether `candidate` is a canonical 16-character lowercase hex match seed. */
export function isValidMatchSeedHex(candidate: unknown): candidate is string {
  return typeof candidate === "string" && MATCH_SEED_HEX_PATTERN.test(candidate);
}

/** Reports whether `candidate` is a canonical 64-character lowercase hex SHA-256 digest. */
export function isValidDigestHex(candidate: unknown): candidate is string {
  return typeof candidate === "string" && DIGEST_HEX_PATTERN.test(candidate);
}

/** Reports whether `headerName` is a valid non-empty RFC 9110 HTTP header token. */
export function isValidHttpHeaderName(headerName: string): boolean {
  return headerName.length > 0 && HTTP_HEADER_NAME_PATTERN.test(headerName);
}

/** Reports whether `headerValue` contains no forbidden control characters (`\r`, `\n`, `\0`, or CTLs). */
export function isValidHttpHeaderValue(headerValue: string): boolean {
  for (let i = 0; i < headerValue.length; i += 1) {
    const codeUnit = headerValue.charCodeAt(i);
    if (codeUnit === 0x09) {
      continue;
    }
    if (codeUnit < 0x20 || codeUnit === 0x7f) {
      return false;
    }
  }
  return true;
}

/** Computes the exact UTF-8 encoded byte length of `text`. */
export function utf8ByteLength(text: string): number {
  return UTF8_ENCODER.encode(text).byteLength;
}

/** Computes the deterministic offline token estimate (`Math.ceil(utf8Bytes / 4)`). */
export function estimateTokensFromText(text: string): number {
  return Math.ceil(utf8ByteLength(text) / 4);
}

/** Encodes raw bytes into standard RFC 4648 base64 without using Node-only `Buffer`. */
export function encodeUint8ArrayToBase64(bytes: Uint8Array): string {
  const chunks: string[] = [];
  for (let i = 0; i < bytes.length; i += 3) {
    const firstByte = bytes[i]!;
    const hasSecond = i + 1 < bytes.length;
    const hasThird = i + 2 < bytes.length;
    const secondByte = hasSecond ? bytes[i + 1]! : 0;
    const thirdByte = hasThird ? bytes[i + 2]! : 0;
    const triplet = (firstByte << 16) | (secondByte << 8) | thirdByte;
    chunks.push(
      BASE64_ALPHABET[(triplet >> 18) & 0x3f]!,
      BASE64_ALPHABET[(triplet >> 12) & 0x3f]!,
      hasSecond ? BASE64_ALPHABET[(triplet >> 6) & 0x3f]! : "=",
      hasThird ? BASE64_ALPHABET[triplet & 0x3f]! : "="
    );
  }
  return chunks.join("");
}

/** Parses JSON without reflecting raw V8 syntax excerpts into caller-visible errors. */
export function parseJsonSafely(
  rawText: string
): { readonly ok: true; readonly value: unknown } | { readonly ok: false } {
  try {
    return { ok: true, value: JSON.parse(rawText) };
  } catch {
    return { ok: false };
  }
}

/** Reports whether an unknown thrown value represents an `AbortError`. */
export function isAbortError(caughtError: unknown): boolean {
  if (typeof caughtError !== "object" || caughtError === null) {
    return false;
  }
  const namedError = caughtError as { readonly name?: unknown };
  return namedError.name === "AbortError" || namedError.name === "TimeoutError";
}

/** Verifies every own key on `record` belongs to `allowedKeys`. */
export function findUnknownObjectKey(
  record: Record<string, unknown>,
  allowedKeys: ReadonlySet<string>
): string | null {
  for (const key of Object.keys(record)) {
    if (!allowedKeys.has(key)) {
      return key;
    }
  }
  return null;
}

/** Checks whether a hostname is one of the canonical loopback addresses (`127.0.0.1`, `[::1]`, `localhost`). */
export function isCanonicalLoopbackHostname(hostname: string): boolean {
  const lowered = hostname.toLowerCase();
  return lowered === "127.0.0.1" || lowered === "[::1]" || lowered === "localhost";
}

/** Abort-aware timer sleep helper used when callers omit a custom `sleepFn`. */
export function defaultAbortableSleep(delayMs: number, signal: AbortSignal): Promise<void> {
  if (signal.aborted) {
    return Promise.reject(new DOMException("Aborted", "AbortError"));
  }
  if (delayMs <= 0) {
    return Promise.resolve();
  }
  return new Promise((resolve, reject) => {
    const handleAbort = (): void => {
      clearTimeout(timerHandle);
      reject(new DOMException("Aborted", "AbortError"));
    };
    const timerHandle = setTimeout(() => {
      signal.removeEventListener("abort", handleAbort);
      resolve();
    }, delayMs);
    signal.addEventListener("abort", handleAbort, { once: true });
  });
}
