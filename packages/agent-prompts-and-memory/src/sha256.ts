/**
 * Synchronous, browser-safe, zero-dependency FIPS 180-4 SHA-256 implementation
 * matching `sim_core::MemoryEnvelope::compute_payload_digest` over raw UTF-8 bytes
 * (`design.md` §2.3.5, `INV-5`, `INV-7`).
 */

import { okResult, singleDetailError } from "./results.js";
import type { PromptMemoryResult } from "./types.js";

/** Shared UTF-8 encoder for raw byte digestion. */
const UTF8_TEXT_ENCODER = new TextEncoder();

/** FIPS 180-4 initial hash values (first 32 bits of fractional parts of square roots of first 8 primes). */
const INITIAL_HASH_WORDS = new Uint32Array([
  0x6a09e667,
  0xbb67ae85,
  0x3c6ef372,
  0xa54ff53a,
  0x510e527f,
  0x9b05688c,
  0x1f83d9ab,
  0x5be0cd19
]);

/** FIPS 180-4 round constants (first 32 bits of fractional parts of cube roots of first 64 primes). */
const ROUND_CONSTANTS = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
]);

/** Rotates a 32-bit unsigned integer right by `shiftBits`. */
function rotateRight(word: number, shiftBits: number): number {
  return (word >>> shiftBits) | (word << (32 - shiftBits));
}

/** Pads `rawBytes` per FIPS 180-4 §5.1.1 into an exact multiple of 64 bytes. */
function padSha256Message(rawBytes: Uint8Array): Uint8Array {
  const byteLength = rawBytes.byteLength;
  const remainder = (byteLength + 9) % 64;
  const paddedLength = byteLength + 9 + (remainder === 0 ? 0 : 64 - remainder);
  const padded = new Uint8Array(paddedLength);
  padded.set(rawBytes, 0);
  padded[byteLength] = 0x80;

  const bitLength = byteLength * 8;
  const highBits = Math.floor(bitLength / 0x1_0000_0000);
  const lowBits = bitLength >>> 0;
  const lengthOffset = paddedLength - 8;
  const view = new DataView(padded.buffer);
  view.setUint32(lengthOffset, highBits, false);
  view.setUint32(lengthOffset + 4, lowBits, false);
  return padded;
}

/** Computes lowercase 64-character FIPS 180-4 SHA-256 hex digest over raw bytes. */
export function sha256HexFromBytes(rawBytes: Uint8Array): string {
  const padded = padSha256Message(rawBytes);
  const view = new DataView(padded.buffer);
  const schedule = new Uint32Array(64);

  let hash0 = INITIAL_HASH_WORDS[0]!;
  let hash1 = INITIAL_HASH_WORDS[1]!;
  let hash2 = INITIAL_HASH_WORDS[2]!;
  let hash3 = INITIAL_HASH_WORDS[3]!;
  let hash4 = INITIAL_HASH_WORDS[4]!;
  let hash5 = INITIAL_HASH_WORDS[5]!;
  let hash6 = INITIAL_HASH_WORDS[6]!;
  let hash7 = INITIAL_HASH_WORDS[7]!;

  for (let blockOffset = 0; blockOffset < padded.byteLength; blockOffset += 64) {
    for (let index = 0; index < 16; index += 1) {
      schedule[index] = view.getUint32(blockOffset + index * 4, false);
    }
    for (let index = 16; index < 64; index += 1) {
      const previousFifteen = schedule[index - 15]!;
      const previousTwo = schedule[index - 2]!;
      const sigma0 =
        rotateRight(previousFifteen, 7) ^
        rotateRight(previousFifteen, 18) ^
        (previousFifteen >>> 3);
      const sigma1 =
        rotateRight(previousTwo, 17) ^
        rotateRight(previousTwo, 19) ^
        (previousTwo >>> 10);
      schedule[index] =
        (schedule[index - 16]! + sigma0 + schedule[index - 7]! + sigma1) >>> 0;
    }

    let wordA = hash0;
    let wordB = hash1;
    let wordC = hash2;
    let wordD = hash3;
    let wordE = hash4;
    let wordF = hash5;
    let wordG = hash6;
    let wordH = hash7;

    for (let round = 0; round < 64; round += 1) {
      const upperSigma1 =
        rotateRight(wordE, 6) ^ rotateRight(wordE, 11) ^ rotateRight(wordE, 25);
      const choose = (wordE & wordF) ^ (~wordE & wordG);
      const roundSumOne =
        (wordH + upperSigma1 + choose + ROUND_CONSTANTS[round]! + schedule[round]!) >>> 0;
      const upperSigma0 =
        rotateRight(wordA, 2) ^ rotateRight(wordA, 13) ^ rotateRight(wordA, 22);
      const majority = (wordA & wordB) ^ (wordA & wordC) ^ (wordB & wordC);
      const roundSumTwo = (upperSigma0 + majority) >>> 0;

      wordH = wordG;
      wordG = wordF;
      wordF = wordE;
      wordE = (wordD + roundSumOne) >>> 0;
      wordD = wordC;
      wordC = wordB;
      wordB = wordA;
      wordA = (roundSumOne + roundSumTwo) >>> 0;
    }

    hash0 = (hash0 + wordA) >>> 0;
    hash1 = (hash1 + wordB) >>> 0;
    hash2 = (hash2 + wordC) >>> 0;
    hash3 = (hash3 + wordD) >>> 0;
    hash4 = (hash4 + wordE) >>> 0;
    hash5 = (hash5 + wordF) >>> 0;
    hash6 = (hash6 + wordG) >>> 0;
    hash7 = (hash7 + wordH) >>> 0;
  }

  return (
    hash0.toString(16).padStart(8, "0") +
    hash1.toString(16).padStart(8, "0") +
    hash2.toString(16).padStart(8, "0") +
    hash3.toString(16).padStart(8, "0") +
    hash4.toString(16).padStart(8, "0") +
    hash5.toString(16).padStart(8, "0") +
    hash6.toString(16).padStart(8, "0") +
    hash7.toString(16).padStart(8, "0")
  );
}

/** Computes SHA-256 hex digest over a pre-verified well-formed UTF-16 string. */
export function sha256HexFromWellFormedString(utf8Text: string): string {
  return sha256HexFromBytes(UTF8_TEXT_ENCODER.encode(utf8Text));
}

/**
 * Computes a synchronous pure-TypeScript FIPS 180-4 SHA-256 lowercase 64-character hex digest
 * over the UTF-8 encoding of `utf8Text`.
 * Returns `INVALID_JSON` when `utf8Text` is not a well-formed UTF-16 string.
 */
export function computeSha256Hex(utf8Text: string): PromptMemoryResult<string> {
  if (typeof utf8Text !== "string" || !utf8Text.isWellFormed()) {
    return singleDetailError(
      "INVALID_JSON",
      "Input text is not a well-formed UTF-16 string.",
      "$",
      "ILL_FORMED_UTF16",
      "String contains unpaired UTF-16 surrogates."
    );
  }
  return okResult(sha256HexFromWellFormedString(utf8Text));
}
