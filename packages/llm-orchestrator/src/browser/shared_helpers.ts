/**
 * Shared pure browser-safe helper utilities for result construction, validation,
 * `CINV-2` prompt/memory error classification, deterministic UTF-8 sizing,
 * bounded-chunk base64 encoding, and non-reflecting JSON parsing.
 */

import type { PromptMemoryError } from "@open-hex/agent-prompts-and-memory";
import type { FowErrorCode, ValidationError } from "@open-hex/protocol-types";
import { MAX_INT32_TIMEOUT_MS } from "./constants.js";
import type {
  OrchestratorError,
  OrchestratorErrorCode,
  OrchestratorResult
} from "./types.js";

/** Reusable UTF-8 text encoder shared across browser-safe modules. */
const UTF8_ENCODER = new TextEncoder();

/** Reusable ASCII text decoder for chunked base64 output strings. */
const ASCII_DECODER = new TextDecoder("ascii");

/** Standard RFC 4648 base64 ASCII byte lookup table (64 entries). */
const BASE64_CHAR_CODES = UTF8_ENCODER.encode(
  "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
);

/** ASCII byte value for the base64 padding character `'='`. */
const BASE64_PADDING_BYTE = 0x3d;

/** Input slice size in bytes per base64 chunk (24 KiB, exact multiple of 3 bytes). */
const BASE64_CHUNK_INPUT_BYTES = 24_576;

/** Cut 6 error codes representing `CINV-2` isolation or ground-truth taint violations. */
const CINV2_PROMPT_MEMORY_ERROR_CODES: ReadonlySet<string> = new Set([
  "TAINTED_GROUND_TRUTH_FIELD",
  "CROSS_FACTION_ISOLATION_VIOLATION",
  "MEMORY_SCOPE_MISMATCH"
]);

/** RFC 9110 HTTP token header-name pattern. */
const HTTP_HEADER_NAME_PATTERN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;

/** Lowercase 16-character hexadecimal match seed pattern. */
const MATCH_SEED_HEX_PATTERN = /^[0-9a-f]{16}$/;

/** Lowercase 64-character hexadecimal SHA-256 digest pattern. */
const DIGEST_HEX_PATTERN = /^[0-9a-f]{64}$/;

/**
 * Wraps `value` in a successful discriminated `OrchestratorResult`.
 *
 * @param value - Payload value returned on success.
 * @returns `{ ok: true, value }`.
 */
export function okResult<Value>(value: Value): OrchestratorResult<Value> {
  return { ok: true, value };
}

/**
 * Builds a structured non-secret `OrchestratorError` payload.
 *
 * @param code - Closed `OrchestratorErrorCode` classifying the failure.
 * @param message - Non-secret human-readable diagnostic message.
 * @param retryable - Whether callers may retry the failed operation.
 * @param extras - Optional retry hint, upstream cause code, or Cut 5 engine error metadata.
 * @returns Structured `OrchestratorError`.
 */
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

/**
 * Wraps a structured `OrchestratorError` inside a failed `OrchestratorResult`.
 *
 * @param code - Closed `OrchestratorErrorCode` classifying the failure.
 * @param message - Non-secret human-readable diagnostic message.
 * @param retryable - Whether callers may retry the failed operation.
 * @param extras - Optional retry hint, upstream cause code, or Cut 5 engine error metadata.
 * @returns `{ ok: false, error }`.
 */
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

/**
 * Reports whether a Cut 6 `PromptMemoryError` represents a `CINV-2` taint or
 * cross-faction isolation violation.
 *
 * @param promptError - Structured error returned by `@open-hex/agent-prompts-and-memory`.
 * @returns `true` when `promptError.code` is one of the `CINV-2` error codes.
 */
export function isCinv2PromptMemoryError(promptError: PromptMemoryError): boolean {
  return CINV2_PROMPT_MEMORY_ERROR_CODES.has(promptError.code);
}

/**
 * Reports whether `candidate` is a non-null plain object (excluding arrays and class instances).
 *
 * @param candidate - Unknown runtime value to test.
 * @returns `true` when `candidate` is a plain JSON-like record.
 */
export function isPlainObject(candidate: unknown): candidate is Record<string, unknown> {
  if (typeof candidate !== "object" || candidate === null || Array.isArray(candidate)) {
    return false;
  }
  const prototype = Object.getPrototypeOf(candidate);
  return prototype === Object.prototype || prototype === null;
}

/**
 * Compares two strings deterministically in UTF-16 code-point order.
 *
 * @param left - First string to compare.
 * @param right - Second string to compare.
 * @returns `-1` when `left < right`, `1` when `left > right`, or `0` when equal.
 */
export function compareCodePoints(left: string, right: string): number {
  if (left < right) {
    return -1;
  }
  if (left > right) {
    return 1;
  }
  return 0;
}

/**
 * Converts ASCII uppercase letters (`A`–`Z`) in `text` to lowercase (`a`–`z`) without
 * regular expressions, preserving non-ASCII characters and exact UTF-16 code-unit length.
 *
 * @param text - Input string to convert.
 * @returns String with ASCII uppercase letters lowered and identical UTF-16 length.
 */
export function toAsciiLowerCase(text: string): string {
  let converted = "";
  let changed = false;
  for (let i = 0; i < text.length; i += 1) {
    const charCode = text.charCodeAt(i);
    if (charCode >= 0x41 && charCode <= 0x5a) {
      if (!changed) {
        converted = text.slice(0, i);
        changed = true;
      }
      converted += String.fromCharCode(charCode + 0x20);
    } else if (changed) {
      converted += text[i]!;
    }
  }
  return changed ? converted : text;
}

/**
 * Reports whether `candidate` is a safe integer within `[minimum, maximum]`.
 *
 * @param candidate - Unknown value to inspect.
 * @param minimum - Inclusive lower bound.
 * @param maximum - Inclusive upper bound.
 * @returns `true` when `candidate` is a safe integer inside the closed interval.
 */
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

/**
 * Reports whether `candidate` is a canonical 16-character lowercase hex match seed.
 *
 * @param candidate - Unknown value to validate.
 * @returns `true` when `candidate` matches `/^[0-9a-f]{16}$/`.
 */
export function isValidMatchSeedHex(candidate: unknown): candidate is string {
  return typeof candidate === "string" && MATCH_SEED_HEX_PATTERN.test(candidate);
}

/**
 * Reports whether `candidate` is a canonical 64-character lowercase hex SHA-256 digest.
 *
 * @param candidate - Unknown value to validate.
 * @returns `true` when `candidate` matches `/^[0-9a-f]{64}$/`.
 */
export function isValidDigestHex(candidate: unknown): candidate is string {
  return typeof candidate === "string" && DIGEST_HEX_PATTERN.test(candidate);
}

/**
 * Reports whether `headerName` is a valid non-empty RFC 9110 HTTP header token.
 *
 * @param headerName - Candidate HTTP header name.
 * @returns `true` when every character belongs to the RFC 9110 token alphabet.
 */
export function isValidHttpHeaderName(headerName: string): boolean {
  return headerName.length > 0 && HTTP_HEADER_NAME_PATTERN.test(headerName);
}

/**
 * Reports whether `headerValue` contains no forbidden control characters (`\r`, `\n`, `\0`, or CTLs).
 *
 * @param headerValue - Candidate HTTP header value (HTAB `0x09` is permitted).
 * @returns `true` when `headerValue` is safe to send in an HTTP header.
 */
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

/**
 * Computes the exact UTF-8 encoded byte length of `text`.
 *
 * @param text - String to measure.
 * @returns UTF-8 byte count.
 */
export function utf8ByteLength(text: string): number {
  return UTF8_ENCODER.encode(text).byteLength;
}

/**
 * Computes the deterministic offline token estimate (`Math.ceil(utf8Bytes / 4)`).
 *
 * @param text - Prompt or completion text to estimate.
 * @returns Non-negative integer token estimate.
 */
export function estimateTokensFromText(text: string): number {
  return Math.ceil(utf8ByteLength(text) / 4);
}

/**
 * Encodes raw bytes into standard RFC 4648 base64 using bounded 24 KiB chunks without
 * Node-only `Buffer` or per-character string array heap amplification.
 *
 * @param bytes - Raw binary payload to encode.
 * @returns Standard padded RFC 4648 base64 string.
 */
export function encodeUint8ArrayToBase64(bytes: Uint8Array): string {
  if (bytes.length === 0) {
    return "";
  }
  const chunkOutputBuffer = new Uint8Array((BASE64_CHUNK_INPUT_BYTES / 3) * 4);
  const encodedChunks: string[] = [];

  for (let chunkStart = 0; chunkStart < bytes.length; chunkStart += BASE64_CHUNK_INPUT_BYTES) {
    const chunkEnd = Math.min(bytes.length, chunkStart + BASE64_CHUNK_INPUT_BYTES);
    let outputOffset = 0;
    for (let i = chunkStart; i < chunkEnd; i += 3) {
      const firstByte = bytes[i]!;
      const hasSecond = i + 1 < chunkEnd;
      const hasThird = i + 2 < chunkEnd;
      const secondByte = hasSecond ? bytes[i + 1]! : 0;
      const thirdByte = hasThird ? bytes[i + 2]! : 0;
      const triplet = (firstByte << 16) | (secondByte << 8) | thirdByte;

      chunkOutputBuffer[outputOffset] = BASE64_CHAR_CODES[(triplet >> 18) & 0x3f]!;
      chunkOutputBuffer[outputOffset + 1] = BASE64_CHAR_CODES[(triplet >> 12) & 0x3f]!;
      chunkOutputBuffer[outputOffset + 2] = hasSecond
        ? BASE64_CHAR_CODES[(triplet >> 6) & 0x3f]!
        : BASE64_PADDING_BYTE;
      chunkOutputBuffer[outputOffset + 3] = hasThird
        ? BASE64_CHAR_CODES[triplet & 0x3f]!
        : BASE64_PADDING_BYTE;
      outputOffset += 4;
    }
    encodedChunks.push(ASCII_DECODER.decode(chunkOutputBuffer.subarray(0, outputOffset)));
  }

  return encodedChunks.join("");
}

/**
 * Parses JSON without reflecting raw V8 syntax error excerpts into caller-visible errors.
 *
 * @param rawText - Untrusted JSON text to parse.
 * @returns `{ ok: true, value }` on valid JSON, or `{ ok: false }` on syntax error.
 */
export function parseJsonSafely(
  rawText: string
): { readonly ok: true; readonly value: unknown } | { readonly ok: false } {
  try {
    return { ok: true, value: JSON.parse(rawText) };
  } catch {
    return { ok: false };
  }
}

/**
 * Reports whether an unknown thrown value represents an `AbortError` or `TimeoutError`.
 *
 * @param caughtError - Thrown exception value.
 * @returns `true` when `caughtError` carries `name === "AbortError"` or `"TimeoutError"`.
 */
export function isAbortError(caughtError: unknown): boolean {
  if (typeof caughtError !== "object" || caughtError === null) {
    return false;
  }
  const namedError = caughtError as { readonly name?: unknown };
  return namedError.name === "AbortError" || namedError.name === "TimeoutError";
}

/**
 * Verifies every own enumerable key on `record` belongs to `allowedKeys`.
 *
 * @param record - Plain object to inspect.
 * @param allowedKeys - Closed set of permitted property names.
 * @returns The first unrecognized key name, or `null` when every key is allowed.
 */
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

/**
 * Checks whether `hostname` is one of the canonical loopback addresses
 * (`127.0.0.1`, `[::1]`, or `localhost`).
 *
 * @param hostname - Hostname string (case-insensitive).
 * @returns `true` strictly for canonical loopback hostnames.
 */
export function isCanonicalLoopbackHostname(hostname: string): boolean {
  const lowered = hostname.toLowerCase();
  return lowered === "127.0.0.1" || lowered === "[::1]" || lowered === "localhost";
}

/**
 * Formats an untrusted value for error messages without invoking custom `toString()` methods.
 *
 * @param untrustedValue - Unknown value whose primitive representation is needed.
 * @returns Safe primitive text or `typeof` label for objects and symbols.
 */
export function formatUntrustedPrimitiveSafely(untrustedValue: unknown): string {
  if (
    typeof untrustedValue === "string" ||
    typeof untrustedValue === "number" ||
    typeof untrustedValue === "boolean" ||
    untrustedValue === null ||
    untrustedValue === undefined
  ) {
    return String(untrustedValue);
  }
  return typeof untrustedValue;
}

/**
 * Abort-aware timer sleep helper clamping `delayMs` to finite integers in `[0, 2_147_483_647]`
 * so non-finite or overflowing delays never trigger 32-bit `setTimeout` wraparound.
 *
 * @param delayMs - Desired sleep duration in milliseconds.
 * @param signal - Caller abort signal that rejects the returned promise with `AbortError`.
 * @returns Promise resolving after the clamped delay or rejecting with `DOMException("AbortError")`.
 */
export function defaultAbortableSleep(delayMs: number, signal: AbortSignal): Promise<void> {
  if (signal.aborted) {
    return Promise.reject(new DOMException("Aborted", "AbortError"));
  }
  if (Number.isNaN(delayMs) || delayMs <= 0) {
    return Promise.resolve();
  }
  const clampedDelayMs = !Number.isFinite(delayMs)
    ? MAX_INT32_TIMEOUT_MS
    : Math.min(MAX_INT32_TIMEOUT_MS, Math.floor(delayMs));
  if (clampedDelayMs <= 0) {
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
    }, clampedDelayMs);
    signal.addEventListener("abort", handleAbort, { once: true });
  });
}
