/**
 * Atomic, path-hardened Node filesystem `StorageAdapter` with cross-platform
 * reserved-stem blocking, symlink containment, exclusive `"wx"` staging (`REV-074`),
 * Windows rename retries, and best-effort POSIX directory `fsync` (`REV-038`)
 * (`design.md` §2.3.4; covers `G-5`, `INV-7`).
 */

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import type { OrchestratorResult, StorageAdapter } from "@open-hex/llm-orchestrator";
import { compareCodePoints, errorResult, okResult } from "../../dist/browser/shared_helpers.js";

/** Reserved internal staging suffix hidden from `listKeys()` and forbidden in caller keys. */
const INTERNAL_STAGING_SUFFIX = ".__openhex_tmp";

/** Windows reserved DOS device names rejected case-insensitively before dots on all platforms. */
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
  "LPT1",
  "LPT2",
  "LPT3",
  "LPT4",
  "LPT5",
  "LPT6",
  "LPT7",
  "LPT8",
  "LPT9"
]);

/** Maximum Windows transient rename retry attempts on `EPERM` / `EACCES` / `EBUSY`. */
const WIN32_RENAME_MAX_RETRIES = 3;

/** Delay in milliseconds between Windows transient rename retries. */
const WIN32_RENAME_RETRY_DELAY_MS = 25;

/** Platform error codes safely ignored during best-effort POSIX parent-directory `fsync`. */
const IGNORED_DIR_FSYNC_ERROR_CODES: ReadonlySet<string> = new Set([
  "EINVAL",
  "EPERM",
  "EISDIR",
  "EBADF",
  "EACCES",
  "ENOTSUP"
]);

/** Extracts a POSIX errno string code from an unknown filesystem exception. */
function getErrnoCode(caughtError: unknown): string {
  if (typeof caughtError === "object" && caughtError !== null && "code" in caughtError) {
    const code = (caughtError as { readonly code?: unknown }).code;
    return typeof code === "string" ? code : "";
  }
  return "";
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
    const baseStem = (dotIndex >= 0 ? segment.slice(0, dotIndex) : segment).toUpperCase();
    if (WINDOWS_RESERVED_STEMS.has(baseStem)) {
      return errorResult(
        "STORAGE_IO_ERROR",
        `Storage key segment "${segment}" uses a reserved Windows device stem.`,
        false
      );
    }
  }

  return okResult(segments);
}

/** Verifies `candidatePath` resolves strictly inside `realRoot` without crossing symlinks. */
function isContainedWithinRoot(realRoot: string, candidateRealPath: string): boolean {
  const relativePath = path.relative(realRoot, candidateRealPath);
  return (
    relativePath === "" ||
    (!relativePath.startsWith("..") && !path.isAbsolute(relativePath))
  );
}

/** Resolves and verifies containment for `segments` under `realRoot`, optionally creating parents. */
function resolveContainedTarget(
  realRoot: string,
  segments: readonly string[],
  createParents: boolean
): OrchestratorResult<{
  readonly parentDirectory: string;
  readonly targetPath: string;
  readonly parentExists: boolean;
}> {
  let currentPath = realRoot;
  let parentExists = true;

  for (let i = 0; i < segments.length - 1; i += 1) {
    currentPath = path.join(currentPath, segments[i]!);
    let stat: fs.Stats | null = null;
    try {
      stat = fs.lstatSync(currentPath);
    } catch (caughtError) {
      if (getErrnoCode(caughtError) === "ENOENT") {
        stat = null;
      } else {
        return errorResult("STORAGE_IO_ERROR", "Failed to inspect storage directory segment.", false);
      }
    }

    if (stat === null) {
      if (!createParents) {
        parentExists = false;
        currentPath = path.join(currentPath, ...segments.slice(i + 1, segments.length - 1));
        break;
      }
      try {
        fs.mkdirSync(currentPath);
      } catch {
        return errorResult("STORAGE_IO_ERROR", "Failed to create storage parent directory.", false);
      }
      continue;
    }

    if (stat.isSymbolicLink() || !stat.isDirectory()) {
      return errorResult(
        "STORAGE_IO_ERROR",
        "Storage path traverses a symbolic link or non-directory component.",
        false
      );
    }

    let realSegmentPath: string;
    try {
      realSegmentPath = fs.realpathSync(currentPath);
    } catch {
      return errorResult("STORAGE_IO_ERROR", "Failed to canonicalize storage parent directory.", false);
    }
    if (!isContainedWithinRoot(realRoot, realSegmentPath)) {
      return errorResult(
        "STORAGE_IO_ERROR",
        "Storage path escaped configured root directory.",
        false
      );
    }
  }

  const finalSegment = segments[segments.length - 1]!;
  const targetPath = path.join(currentPath, finalSegment);

  if (parentExists) {
    try {
      const targetStat = fs.lstatSync(targetPath);
      if (targetStat.isSymbolicLink() || targetStat.isDirectory()) {
        return errorResult(
          "STORAGE_IO_ERROR",
          "Storage target must not be a symbolic link or directory.",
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
      const code = getErrnoCode(caughtError);
      const isWinTransient =
        process.platform === "win32" &&
        (code === "EPERM" || code === "EACCES" || code === "EBUSY");
      if (!isWinTransient || attempt + 1 >= maxAttempts) {
        throw caughtError;
      }
      await new Promise((resolve) => setTimeout(resolve, WIN32_RENAME_RETRY_DELAY_MS));
    }
  }
}

/** Performs best-effort POSIX parent-directory `fsync` after atomic rename (`REV-038`). */
async function syncParentDirectoryBestEffort(directoryPath: string): Promise<void> {
  let directoryHandle: fs.promises.FileHandle | null = null;
  try {
    directoryHandle = await fs.promises.open(directoryPath, "r");
    await directoryHandle.sync();
  } catch (caughtError) {
    const code = getErrnoCode(caughtError);
    if (!IGNORED_DIR_FSYNC_ERROR_CODES.has(code)) {
      // Ignore best-effort directory fsync failures on filesystems that do not support it.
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
    let stat: fs.Stats;
    try {
      stat = fs.lstatSync(fullPath);
    } catch {
      continue;
    }
    if (stat.isSymbolicLink()) {
      continue;
    }
    const relativeKey = relativePrefix.length > 0 ? `${relativePrefix}/${entryName}` : entryName;
    if (stat.isDirectory()) {
      walkStorageKeys(fullPath, relativeKey, collectedKeys);
    } else if (stat.isFile()) {
      collectedKeys.push(relativeKey);
    }
  }
}

/**
 * Creates an atomic, path-hardened Node filesystem `StorageAdapter` confined to `rootDirectory`.
 *
 * @param rootDirectory - Root directory storing persisted session/memory blobs.
 * @returns Configured `StorageAdapter` on success, or `STORAGE_IO_ERROR` if `rootDirectory` is invalid.
 */
export function createNodeFsStorageAdapter(
  rootDirectory: string
): OrchestratorResult<StorageAdapter> {
  if (typeof rootDirectory !== "string" || rootDirectory.trim().length === 0) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage root directory must be a non-empty path.",
      false
    );
  }

  let realRoot: string;
  try {
    fs.mkdirSync(rootDirectory, { recursive: true });
    const rootStat = fs.lstatSync(rootDirectory);
    if (rootStat.isSymbolicLink() || !rootStat.isDirectory()) {
      return errorResult(
        "STORAGE_IO_ERROR",
        "Storage root directory must be a real non-symlink directory.",
        false
      );
    }
    realRoot = fs.realpathSync(rootDirectory);
  } catch {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Failed to initialize storage root directory.",
      false
    );
  }

  const adapter: StorageAdapter = {
    async readBytes(key: string): Promise<OrchestratorResult<Uint8Array | null>> {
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
    },

    async writeBytesAtomic(key: string, payload: Uint8Array): Promise<OrchestratorResult<void>> {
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
        await syncParentDirectoryBestEffort(resolved.value.parentDirectory);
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
    },

    async deleteKey(key: string): Promise<OrchestratorResult<void>> {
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
    },

    async listKeys(prefix?: string): Promise<OrchestratorResult<readonly string[]>> {
      try {
        const collectedKeys: string[] = [];
        walkStorageKeys(realRoot, "", collectedKeys);
        const sorted = collectedKeys.sort(compareCodePoints);
        if (prefix !== undefined && prefix.length > 0) {
          return okResult(sorted.filter((key) => key.startsWith(prefix)));
        }
        return okResult(sorted);
      } catch {
        return errorResult("STORAGE_IO_ERROR", "Failed to list storage keys.", false);
      }
    }
  };

  return okResult(adapter);
}
