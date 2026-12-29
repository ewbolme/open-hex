/**
 * Atomic, path-hardened Node filesystem `StorageAdapter` with cross-platform
 * reserved-stem blocking, symlink containment, exclusive `"wx"` staging (`REV-074`),
 * Windows rename retries, and POSIX directory `fsync` durability (`REV-038`)
 * (`design.md` §2.3.4; covers `G-5`, `INV-7`).
 */

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import type { OrchestratorResult, StorageAdapter } from "@open-hex/llm-orchestrator";
import { compareCodePoints, errorResult, okResult } from "../../dist/browser/shared_helpers.js";
import { getErrnoCode, isPathContainedWithinRoot } from "./node_utils.js";

/** Reserved internal staging suffix hidden from `listKeys()` and forbidden in caller keys. */
const INTERNAL_STAGING_SUFFIX = ".__openhex_tmp";

/** Windows reserved DOS device names (including superscript ports) rejected before dots on all platforms. */
const WINDOWS_RESERVED_STEMS: ReadonlySet<string> = new Set([
  "CON",
  "PRN",
  "AUX",
  "NUL",
  "COM1",
  "COM2",
  "COM3",
  "COM4",
  "COM5",
  "COM6",
  "COM7",
  "COM8",
  "COM9",
  "COM¹",
  "COM²",
  "COM³",
  "LPT1",
  "LPT2",
  "LPT3",
  "LPT4",
  "LPT5",
  "LPT6",
  "LPT7",
  "LPT8",
  "LPT9",
  "LPT¹",
  "LPT²",
  "LPT³"
]);

/** Maximum Windows transient rename retry attempts on `EPERM` / `EACCES` / `EBUSY`. */
const WIN32_RENAME_MAX_RETRIES = 3;

/** Delay in milliseconds between Windows transient rename retries. */
const WIN32_RENAME_RETRY_DELAY_MS = 25;

/** Platform error codes safely ignored when a filesystem does not support directory `fsync`. */
const IGNORED_DIRECTORY_FSYNC_ERROR_CODES: ReadonlySet<string> = new Set([
  "EINVAL",
  "EPERM",
  "EISDIR",
  "EBADF",
  "EACCES",
  "ENOTSUP"
]);

/** Resolved and containment-verified storage target under the canonical storage root. */
interface ContainedStorageTarget {
  readonly parentDirectory: string;
  readonly targetPath: string;
  readonly parentExists: boolean;
}

/** Validates a single key segment against traversal, control-character, staging, and DOS-device rules. */
function validateSingleStorageSegment(segment: string): OrchestratorResult<void> {
  if (segment.length === 0 || segment === "." || segment === "..") {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage key must not contain empty, current-dir, or parent traversal segments.",
      false
    );
  }
  if (segment.endsWith(".") || segment.endsWith(" ")) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage key segments must not end with trailing dots or spaces.",
      false
    );
  }
  if (segment.endsWith(INTERNAL_STAGING_SUFFIX)) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage key must not use the reserved internal staging suffix.",
      false
    );
  }
  for (let i = 0; i < segment.length; i += 1) {
    const codeUnit = segment.charCodeAt(i);
    if (codeUnit < 0x20 || codeUnit === 0x7f) {
      return errorResult(
        "STORAGE_IO_ERROR",
        "Storage key segments must not contain ASCII control characters.",
        false
      );
    }
  }
  const dotIndex = segment.indexOf(".");
  const baseStem = (dotIndex >= 0 ? segment.slice(0, dotIndex) : segment)
    .trimEnd()
    .toUpperCase();
  if (WINDOWS_RESERVED_STEMS.has(baseStem)) {
    return errorResult(
      "STORAGE_IO_ERROR",
      `Storage key segment "${segment}" uses a reserved Windows device stem.`,
      false
    );
  }
  return okResult(undefined);
}

/** Validates a storage key against the strict cross-platform per-segment allowlist. */
function validateStorageKeySegments(key: string): OrchestratorResult<readonly string[]> {
  if (typeof key !== "string" || key.length === 0) {
    return errorResult("STORAGE_IO_ERROR", "Storage key must be a non-empty string.", false);
  }
  if (
    key.startsWith("/") ||
    key.endsWith("/") ||
    key.includes("\\") ||
    key.includes("\0") ||
    key.includes(":")
  ) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage key contains forbidden path separators, NUL byte, or drive prefix.",
      false
    );
  }

  const segments = key.split("/");
  for (const segment of segments) {
    const segmentValidation = validateSingleStorageSegment(segment);
    if (!segmentValidation.ok) {
      return segmentValidation;
    }
  }
  return okResult(segments);
}

/** Verifies one intermediate directory segment stays inside `realRoot` without crossing symlinks. */
function inspectContainedParentSegment(
  realRoot: string,
  segmentPath: string,
  createParents: boolean
): OrchestratorResult<"exists" | "missing"> {
  let segmentStat: fs.Stats | null = null;
  try {
    segmentStat = fs.lstatSync(segmentPath);
  } catch (caughtError) {
    if (getErrnoCode(caughtError) !== "ENOENT") {
      return errorResult("STORAGE_IO_ERROR", "Failed to inspect storage directory segment.", false);
    }
  }

  if (segmentStat === null) {
    if (!createParents) {
      return okResult("missing");
    }
    try {
      fs.mkdirSync(segmentPath);
      return okResult("exists");
    } catch {
      return errorResult("STORAGE_IO_ERROR", "Failed to create storage parent directory.", false);
    }
  }

  if (segmentStat.isSymbolicLink() || !segmentStat.isDirectory()) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage path traverses a symbolic link or non-directory component.",
      false
    );
  }

  let realSegmentPath: string;
  try {
    realSegmentPath = fs.realpathSync(segmentPath);
  } catch {
    return errorResult("STORAGE_IO_ERROR", "Failed to canonicalize storage parent directory.", false);
  }
  if (!isPathContainedWithinRoot(realRoot, realSegmentPath, true)) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage path escaped configured root directory.",
      false
    );
  }
  return okResult("exists");
}

/** Resolves and verifies containment for `segments` under `realRoot`, optionally creating parents. */
function resolveContainedTarget(
  realRoot: string,
  segments: readonly string[],
  createParents: boolean
): OrchestratorResult<ContainedStorageTarget> {
  let currentPath = realRoot;
  let parentExists = true;

  for (let i = 0; i < segments.length - 1; i += 1) {
    currentPath = path.join(currentPath, segments[i]!);
    const segmentCheck = inspectContainedParentSegment(realRoot, currentPath, createParents);
    if (!segmentCheck.ok) {
      return segmentCheck;
    }
    if (segmentCheck.value === "missing") {
      parentExists = false;
      currentPath = path.join(currentPath, ...segments.slice(i + 1, segments.length - 1));
      break;
    }
  }

  const targetPath = path.join(currentPath, segments[segments.length - 1]!);
  if (parentExists) {
    try {
      const targetStat = fs.lstatSync(targetPath);
      if (targetStat.isSymbolicLink() || !targetStat.isFile()) {
        return errorResult(
          "STORAGE_IO_ERROR",
          "Storage target must be a regular file (not a symbolic link, directory, FIFO, or device).",
          false
        );
      }
    } catch (caughtError) {
      if (getErrnoCode(caughtError) !== "ENOENT") {
        return errorResult("STORAGE_IO_ERROR", "Failed to inspect storage target path.", false);
      }
    }
  }

  return okResult({ parentDirectory: currentPath, targetPath, parentExists });
}

/** Performs atomic file rename with bounded `win32` transient lock retries. */
async function renameWithPlatformRetries(sourcePath: string, targetPath: string): Promise<void> {
  const maxAttempts = process.platform === "win32" ? WIN32_RENAME_MAX_RETRIES + 1 : 1;
  for (let attempt = 0; attempt < maxAttempts; attempt += 1) {
    try {
      await fs.promises.rename(sourcePath, targetPath);
      return;
    } catch (caughtError) {
      const errorCode = getErrnoCode(caughtError);
      const isWinTransient =
        process.platform === "win32" &&
        (errorCode === "EPERM" || errorCode === "EACCES" || errorCode === "EBUSY");
      if (!isWinTransient || attempt + 1 >= maxAttempts) {
        throw caughtError;
      }
      await new Promise((resolve) => setTimeout(resolve, WIN32_RENAME_RETRY_DELAY_MS));
    }
  }
}

/** Performs POSIX parent-directory `fsync`, ignoring unsupported-FS codes while propagating I/O faults. */
async function syncParentDirectoryDurably(directoryPath: string): Promise<void> {
  let directoryHandle: fs.promises.FileHandle | null = null;
  try {
    directoryHandle = await fs.promises.open(directoryPath, "r");
    await directoryHandle.sync();
  } catch (caughtError) {
    const errorCode = getErrnoCode(caughtError);
    if (!IGNORED_DIRECTORY_FSYNC_ERROR_CODES.has(errorCode)) {
      throw caughtError;
    }
  } finally {
    if (directoryHandle !== null) {
      await directoryHandle.close().catch(() => undefined);
    }
  }
}

/** Recursively walks `directoryPath` collecting non-staging file keys relative to `realRoot`. */
function walkStorageKeys(
  directoryPath: string,
  relativePrefix: string,
  collectedKeys: string[]
): void {
  const entries = fs.readdirSync(directoryPath).sort(compareCodePoints);
  for (const entryName of entries) {
    if (entryName.endsWith(INTERNAL_STAGING_SUFFIX)) {
      continue;
    }
    const fullPath = path.join(directoryPath, entryName);
    let entryStat: fs.Stats;
    try {
      entryStat = fs.lstatSync(fullPath);
    } catch (caughtError) {
      if (getErrnoCode(caughtError) === "ENOENT") {
        continue;
      }
      throw caughtError;
    }
    if (entryStat.isSymbolicLink()) {
      continue;
    }
    const relativeKey = relativePrefix.length > 0 ? `${relativePrefix}/${entryName}` : entryName;
    if (entryStat.isDirectory()) {
      walkStorageKeys(fullPath, relativeKey, collectedKeys);
    } else if (entryStat.isFile()) {
      collectedKeys.push(relativeKey);
    }
  }
}

/** Normalizes, validates, and canonicalizes the storage root directory rejecting root symlinks. */
function initializeStorageRoot(rootDirectory: string): OrchestratorResult<string> {
  if (typeof rootDirectory !== "string" || rootDirectory.trim().length === 0) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage root directory must be a non-empty path.",
      false
    );
  }
  const normalizedRoot = path.resolve(rootDirectory);
  try {
    let rootStat: fs.Stats | null = null;
    try {
      rootStat = fs.lstatSync(normalizedRoot);
    } catch (caughtError) {
      if (getErrnoCode(caughtError) !== "ENOENT") {
        throw caughtError;
      }
    }
    if (rootStat === null) {
      fs.mkdirSync(normalizedRoot, { recursive: true });
      rootStat = fs.lstatSync(normalizedRoot);
    }
    if (rootStat.isSymbolicLink() || !rootStat.isDirectory()) {
      return errorResult(
        "STORAGE_IO_ERROR",
        "Storage root directory must be a real non-symlink directory.",
        false
      );
    }
    return okResult(fs.realpathSync(normalizedRoot));
  } catch {
    return errorResult("STORAGE_IO_ERROR", "Failed to initialize storage root directory.", false);
  }
}

/** Reads one validated storage key under `realRoot`, returning `null` when absent. */
async function readStorageEntry(
  realRoot: string,
  key: string
): Promise<OrchestratorResult<Uint8Array | null>> {
  const segmentsResult = validateStorageKeySegments(key);
  if (!segmentsResult.ok) {
    return segmentsResult;
  }
  const resolved = resolveContainedTarget(realRoot, segmentsResult.value, false);
  if (!resolved.ok) {
    return resolved;
  }
  if (!resolved.value.parentExists) {
    return okResult(null);
  }
  try {
    const buffer = await fs.promises.readFile(resolved.value.targetPath);
    return okResult(new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength));
  } catch (caughtError) {
    if (getErrnoCode(caughtError) === "ENOENT") {
      return okResult(null);
    }
    return errorResult("STORAGE_IO_ERROR", "Failed to read storage entry.", false);
  }
}

/** Stages, fsyncs, and atomically renames `payload` into `key` under `realRoot`. */
async function writeStorageEntryAtomic(
  realRoot: string,
  key: string,
  payload: Uint8Array
): Promise<OrchestratorResult<void>> {
  const segmentsResult = validateStorageKeySegments(key);
  if (!segmentsResult.ok) {
    return segmentsResult;
  }
  const resolved = resolveContainedTarget(realRoot, segmentsResult.value, true);
  if (!resolved.ok) {
    return resolved;
  }

  const nonce = crypto.randomBytes(6).toString("hex");
  const stagingPath = `${resolved.value.targetPath}.${process.pid}.${nonce}${INTERNAL_STAGING_SUFFIX}`;
  let fileHandle: fs.promises.FileHandle | null = null;
  let stagingCreated = false;

  try {
    // REV-074: open staging temp file with exclusive "wx" flag to prevent TOCTOU collisions.
    fileHandle = await fs.promises.open(stagingPath, "wx", 0o600);
    stagingCreated = true;
    await fileHandle.writeFile(payload);
    await fileHandle.sync();
    await fileHandle.close();
    fileHandle = null;

    await renameWithPlatformRetries(stagingPath, resolved.value.targetPath);
    stagingCreated = false;
    await syncParentDirectoryDurably(resolved.value.parentDirectory);
    return okResult(undefined);
  } catch {
    if (fileHandle !== null) {
      await fileHandle.close().catch(() => undefined);
    }
    if (stagingCreated) {
      await fs.promises.unlink(stagingPath).catch(() => undefined);
    }
    return errorResult("STORAGE_IO_ERROR", "Atomic storage write failed.", false);
  }
}

/** Idempotently deletes one validated storage key under `realRoot`. */
async function deleteStorageEntry(
  realRoot: string,
  key: string
): Promise<OrchestratorResult<void>> {
  const segmentsResult = validateStorageKeySegments(key);
  if (!segmentsResult.ok) {
    return segmentsResult;
  }
  const resolved = resolveContainedTarget(realRoot, segmentsResult.value, false);
  if (!resolved.ok) {
    return resolved;
  }
  if (!resolved.value.parentExists) {
    return okResult(undefined);
  }
  try {
    await fs.promises.unlink(resolved.value.targetPath);
    return okResult(undefined);
  } catch (caughtError) {
    if (getErrnoCode(caughtError) === "ENOENT") {
      return okResult(undefined);
    }
    return errorResult("STORAGE_IO_ERROR", "Failed to delete storage entry.", false);
  }
}

/** Lists sorted non-staging storage keys under `realRoot`, optionally filtered by `prefix`. */
async function listStorageEntries(
  realRoot: string,
  prefix?: string
): Promise<OrchestratorResult<readonly string[]>> {
  try {
    const collectedKeys: string[] = [];
    walkStorageKeys(realRoot, "", collectedKeys);
    const sortedKeys = collectedKeys.sort(compareCodePoints);
    if (prefix !== undefined && prefix.length > 0) {
      return okResult(sortedKeys.filter((key) => key.startsWith(prefix)));
    }
    return okResult(sortedKeys);
  } catch {
    return errorResult("STORAGE_IO_ERROR", "Failed to list storage keys.", false);
  }
}

/**
 * Creates an atomic, path-hardened Node filesystem `StorageAdapter` confined to `rootDirectory`.
 *
 * Normalizes `rootDirectory` before `lstatSync` to reject symlinked roots (including trailing
 * separators or `/.`), rejects Windows reserved stems and path escapes across all operations,
 * and uses exclusive `"wx"` temp staging with `fsync` before atomic rename.
 *
 * @param rootDirectory - Root directory storing persisted session or memory blobs.
 * @returns Configured `StorageAdapter` on success, or `STORAGE_IO_ERROR` if `rootDirectory` is invalid.
 */
export function createNodeFsStorageAdapter(
  rootDirectory: string
): OrchestratorResult<StorageAdapter> {
  const rootResult = initializeStorageRoot(rootDirectory);
  if (!rootResult.ok) {
    return rootResult;
  }
  const realRoot = rootResult.value;
  return okResult({
    readBytes: (key) => readStorageEntry(realRoot, key),
    writeBytesAtomic: (key, payload) => writeStorageEntryAtomic(realRoot, key, payload),
    deleteKey: (key) => deleteStorageEntry(realRoot, key),
    listKeys: (prefix) => listStorageEntries(realRoot, prefix)
  });
}
