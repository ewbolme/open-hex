/**
 * Shared Node filesystem, errno inspection, path-containment, bounded UTF-8 file
 * reading, and ZIP local-header signature helpers reused across Node runtime modules.
 */

import fs from "node:fs";
import path from "node:path";
import type { OrchestratorErrorCode, OrchestratorResult } from "@open-hex/llm-orchestrator";
import { errorResult, okResult } from "../../dist/browser/shared_helpers.js";

/**
 * Extracts the string POSIX/Windows `code` property from an unknown thrown error.
 *
 * @param caughtError - Unknown value caught from a Node filesystem or I/O call.
 * @returns Errno code string (such as `"ENOENT"` or `"EACCES"`), or `""` when absent.
 */
export function getErrnoCode(caughtError: unknown): string {
  if (typeof caughtError === "object" && caughtError !== null && "code" in caughtError) {
    const errorCode = (caughtError as { readonly code?: unknown }).code;
    return typeof errorCode === "string" ? errorCode : "";
  }
  return "";
}

/**
 * Reports whether `bytes` begins with the 4-byte ZIP Local File Header signature (`PK\x03\x04`).
 *
 * @param bytes - Binary buffer or byte view to inspect.
 * @returns `true` when `bytes` has at least 4 bytes starting with `0x50 0x4b 0x03 0x04`.
 */
export function hasZipLocalFileSignature(bytes: Uint8Array): boolean {
  return (
    bytes.length >= 4 &&
    bytes[0] === 0x50 &&
    bytes[1] === 0x4b &&
    bytes[2] === 0x03 &&
    bytes[3] === 0x04
  );
}

/**
 * Verifies that a canonicalized filesystem path resides inside `realRoot` without
 * misclassifying valid `..`-prefixed filenames (such as `..cache` or `..bundle.js`)
 * as parent-directory traversal.
 *
 * @param realRoot - Canonical root directory path.
 * @param candidateRealPath - Canonical candidate target path to test.
 * @param allowRootItself - Whether `candidateRealPath === realRoot` is permitted.
 * @returns `true` when `candidateRealPath` stays strictly contained within `realRoot`.
 */
export function isPathContainedWithinRoot(
  realRoot: string,
  candidateRealPath: string,
  allowRootItself: boolean
): boolean {
  const relativePath = path.relative(realRoot, candidateRealPath);
  if (relativePath === "") {
    return allowRootItself;
  }
  return (
    relativePath !== ".." &&
    !relativePath.startsWith(`..${path.sep}`) &&
    !path.isAbsolute(relativePath)
  );
}

/**
 * Reads a UTF-8 text file strictly after confirming via `statSync` that it is a regular
 * file within `maxBytes`, preventing hangs on directories/FIFOs and unbounded heap allocation.
 *
 * @param filePath - Filesystem path to read.
 * @param maxBytes - Inclusive maximum permitted byte size.
 * @param errorCode - Structured `OrchestratorErrorCode` returned on any I/O or limit violation.
 * @param descriptionLabel - Human-readable file role label (e.g. `"Configuration file"`).
 * @returns Decoded UTF-8 file text on success, or a structured `OrchestratorResult` error.
 */
export function readBoundedRegularUtf8File(
  filePath: string,
  maxBytes: number,
  errorCode: OrchestratorErrorCode,
  descriptionLabel: string
): OrchestratorResult<string> {
  let fileStat: fs.Stats;
  try {
    fileStat = fs.statSync(filePath);
  } catch {
    return errorResult(errorCode, `${descriptionLabel} could not be read: "${filePath}".`, false);
  }
  if (!fileStat.isFile()) {
    return errorResult(
      errorCode,
      `${descriptionLabel} must be a regular file: "${filePath}".`,
      false
    );
  }
  if (fileStat.size > maxBytes) {
    return errorResult(
      errorCode,
      `${descriptionLabel} "${filePath}" exceeds maximum allowed size (${maxBytes} bytes).`,
      false
    );
  }
  let rawBuffer: Buffer;
  try {
    rawBuffer = fs.readFileSync(filePath);
  } catch {
    return errorResult(errorCode, `${descriptionLabel} could not be read: "${filePath}".`, false);
  }
  if (rawBuffer.byteLength > maxBytes) {
    return errorResult(
      errorCode,
      `${descriptionLabel} "${filePath}" exceeds maximum allowed size (${maxBytes} bytes).`,
      false
    );
  }
  return okResult(rawBuffer.toString("utf8"));
}
