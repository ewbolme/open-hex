/**
 * In-memory canonical `.openhex` ZIP packer enforcing all Cut 1 `scenario_schema`
 * limits (`MAX_ARCHIVE_ENTRIES`, `MAX_SINGLE_FILE_BYTES`, `MAX_TOTAL_DECOMPRESSED_BYTES`,
 * `MAX_ARCHIVE_COMPRESSED_BYTES`, `MAX_REL_PATH_BYTES`, `MAX_REL_PATH_SEGMENTS`),
 * pre-read `lstat` enforcement (`REV-108`), and feature-detected `zlib.crc32`
 * with IEEE 802.3 fallback (`REV-035`) (`design.md` §2.3.3; covers `G-4`, `INV-6`).
 */

import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import {
  MAX_ARCHIVE_COMPRESSED_BYTES,
  MAX_ARCHIVE_ENTRIES,
  MAX_REL_PATH_BYTES,
  MAX_REL_PATH_SEGMENTS,
  MAX_SINGLE_FILE_BYTES,
  MAX_TOTAL_DECOMPRESSED_BYTES,
  type OrchestratorResult
} from "@open-hex/llm-orchestrator";
import { compareCodePoints, errorResult, okResult } from "../../dist/browser/shared_helpers.js";

/** ZIP General Purpose Bit Flag bit 11 (Language Encoding / UTF-8 Flag, EFS). */
const ZIP_UTF8_EFS_FLAG = 0x0800;

/** ZIP Local File Header 4-byte signature (`PK\x03\x04`). */
const ZIP_LOCAL_HEADER_SIGNATURE = 0x04034b50;

/** ZIP Central Directory File Header 4-byte signature (`PK\x01\x02`). */
const ZIP_CENTRAL_HEADER_SIGNATURE = 0x02014b50;

/** ZIP End of Central Directory 4-byte signature (`PK\x05\x06`). */
const ZIP_EOCD_SIGNATURE = 0x06054b50;

/** Lazily initialized IEEE 802.3 CRC-32 lookup table used when `zlib.crc32` is unavailable. */
let fallbackCrc32Table: Uint32Array | null = null;

/** Validated regular file discovered during directory traversal prior to content read. */
interface DiscoveredArchiveFile {
  readonly relativePath: string;
  readonly absolutePath: string;
  readonly expectedSize: number;
}

/** Mutable walk accumulators shared across recursive scenario directory traversal. */
interface ArchiveWalkState {
  readonly discoveredFiles: DiscoveredArchiveFile[];
  readonly lowerPathKinds: Map<string, "file" | "dir">;
  totalWalkedEntries: number;
  totalDecompressedBytes: number;
}

/** Compressed or stored archive entry ready for canonical ZIP serialization. */
interface PreparedZipEntry {
  readonly nameBytes: Buffer;
  readonly compressionMethod: number;
  readonly crc32: number;
  readonly compressedBytes: Buffer;
  readonly uncompressedSize: number;
}

/** Computes IEEE 802.3 CRC-32 via Node `zlib.crc32` when available, falling back to pure JS (`REV-035`). */
function computeCrc32(bytes: Buffer): number {
  const zlibWithCrc = zlib as typeof zlib & {
    readonly crc32?: (input: Buffer | Uint8Array) => number;
  };
  if (typeof zlibWithCrc.crc32 === "function") {
    return zlibWithCrc.crc32(bytes) >>> 0;
  }
  if (fallbackCrc32Table === null) {
    const table = new Uint32Array(256);
    for (let i = 0; i < 256; i += 1) {
      let crc = i;
      for (let bit = 0; bit < 8; bit += 1) {
        crc = (crc & 1) !== 0 ? 0xedb88320 ^ (crc >>> 1) : crc >>> 1;
      }
      table[i] = crc >>> 0;
    }
    fallbackCrc32Table = table;
  }
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i += 1) {
    crc = fallbackCrc32Table[(crc ^ bytes[i]!) & 0xff]! ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/** Reports whether `codePoint` is an ASCII/C1 control, Bidi control, zero-width, or BOM character. */
function isForbiddenPathCodePoint(codePoint: number): boolean {
  if (codePoint <= 0x1f || (codePoint >= 0x7f && codePoint <= 0x9f)) {
    return true;
  }
  if (
    codePoint === 0x061c ||
    codePoint === 0x200b ||
    codePoint === 0x200c ||
    codePoint === 0x200d ||
    codePoint === 0x200e ||
    codePoint === 0x200f ||
    codePoint === 0x2060 ||
    codePoint === 0xfeff
  ) {
    return true;
  }
  return (
    (codePoint >= 0x202a && codePoint <= 0x202e) ||
    (codePoint >= 0x2066 && codePoint <= 0x2069)
  );
}

/** Validates one archive entry segment name and combined POSIX relative path against Cut 1 rules. */
function validateArchiveRelativePath(
  entryName: string,
  relativePath: string,
  segmentCount: number
): OrchestratorResult<void> {
  if (
    entryName.length === 0 ||
    entryName === "." ||
    entryName === ".." ||
    entryName.includes("/") ||
    entryName.includes("\\") ||
    entryName.includes(":") ||
    entryName.includes("\0")
  ) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario entry name contains forbidden separator, colon, NUL, or traversal token.",
      false
    );
  }
  for (const character of entryName) {
    if (isForbiddenPathCodePoint(character.codePointAt(0)!)) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        "Scenario entry name contains forbidden control, Unicode Bidi, zero-width, or BOM character.",
        false
      );
    }
  }
  if (segmentCount > MAX_REL_PATH_SEGMENTS) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Scenario relative path exceeds MAX_REL_PATH_SEGMENTS (${MAX_REL_PATH_SEGMENTS}).`,
      false
    );
  }
  if (Buffer.byteLength(relativePath, "utf8") > MAX_REL_PATH_BYTES) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Scenario relative path exceeds MAX_REL_PATH_BYTES (${MAX_REL_PATH_BYTES}).`,
      false
    );
  }
  return okResult(undefined);
}

/** Lowers strictly ASCII uppercase letters (`A`–`Z`) for case-insensitive collision detection. */
function toAsciiLowerCase(input: string): string {
  return input.replace(/[A-Z]/g, (character) => character.toLowerCase());
}

/** Validates one filesystem entry via `lstat`, enforces Cut 1 size/collision ceilings, and recurses on subdirs. */
async function inspectArchiveEntry(
  currentDirectory: string,
  entryName: string,
  relativePrefix: string,
  depth: number,
  walkState: ArchiveWalkState
): Promise<OrchestratorResult<void>> {
  walkState.totalWalkedEntries += 1;
  if (walkState.totalWalkedEntries > MAX_ARCHIVE_ENTRIES) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Scenario directory exceeds MAX_ARCHIVE_ENTRIES (${MAX_ARCHIVE_ENTRIES}) combined files and subdirectories.`,
      false
    );
  }

  const nextDepth = depth + 1;
  const relativePath = relativePrefix.length > 0 ? `${relativePrefix}/${entryName}` : entryName;
  const pathValidation = validateArchiveRelativePath(entryName, relativePath, nextDepth);
  if (!pathValidation.ok) {
    return pathValidation;
  }

  const absolutePath = path.join(currentDirectory, entryName);
  let entryStat: fs.Stats;
  try {
    entryStat = await fs.promises.lstat(absolutePath);
  } catch {
    return errorResult("SCENARIO_ARCHIVE_ERROR", "Failed to inspect scenario entry metadata.", false);
  }
  if (entryStat.isSymbolicLink()) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Symbolic links and junctions are forbidden inside scenario packs.",
      false
    );
  }

  const loweredPath = toAsciiLowerCase(relativePath);
  if (walkState.lowerPathKinds.has(loweredPath)) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "ASCII case-insensitive path collision detected inside scenario pack.",
      false
    );
  }

  if (entryStat.isDirectory()) {
    walkState.lowerPathKinds.set(loweredPath, "dir");
    return await walkArchiveDirectory(absolutePath, relativePath, nextDepth, walkState);
  }
  if (!entryStat.isFile()) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario directory contains unsupported non-file, non-directory filesystem entry.",
      false
    );
  }

  // REV-108: enforce per-file and total size ceilings BEFORE reading file bytes into RAM.
  if (entryStat.size > MAX_SINGLE_FILE_BYTES) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Scenario file exceeds MAX_SINGLE_FILE_BYTES (${MAX_SINGLE_FILE_BYTES}).`,
      false
    );
  }
  walkState.totalDecompressedBytes += entryStat.size;
  if (walkState.totalDecompressedBytes > MAX_TOTAL_DECOMPRESSED_BYTES) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Scenario files exceed MAX_TOTAL_DECOMPRESSED_BYTES (${MAX_TOTAL_DECOMPRESSED_BYTES}).`,
      false
    );
  }

  walkState.lowerPathKinds.set(loweredPath, "file");
  walkState.discoveredFiles.push({
    relativePath,
    absolutePath,
    expectedSize: entryStat.size
  });
  return okResult(undefined);
}

/** Walks one scenario directory level in deterministic code-point order enforcing Cut 1 limits. */
async function walkArchiveDirectory(
  currentDirectory: string,
  relativePrefix: string,
  depth: number,
  walkState: ArchiveWalkState
): Promise<OrchestratorResult<void>> {
  let entryNames: string[];
  try {
    entryNames = (await fs.promises.readdir(currentDirectory)).sort(compareCodePoints);
  } catch {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Failed to read directory entries while packing scenario.",
      false
    );
  }

  for (const entryName of entryNames) {
    const entryResult = await inspectArchiveEntry(
      currentDirectory,
      entryName,
      relativePrefix,
      depth,
      walkState
    );
    if (!entryResult.ok) {
      return entryResult;
    }
  }
  return okResult(undefined);
}

/** Normalizes `scenarioDirectory`, rejects root symlinks, and returns sorted regular files (`REV-108`). */
async function collectArchiveFiles(
  scenarioDirectory: string
): Promise<OrchestratorResult<DiscoveredArchiveFile[]>> {
  const normalizedRoot = path.resolve(scenarioDirectory);
  let rootStat: fs.Stats;
  try {
    rootStat = await fs.promises.lstat(normalizedRoot);
  } catch {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario directory does not exist or cannot be inspected.",
      false
    );
  }
  if (rootStat.isSymbolicLink() || !rootStat.isDirectory()) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario root must be a regular non-symlink directory.",
      false
    );
  }

  const walkState: ArchiveWalkState = {
    discoveredFiles: [],
    lowerPathKinds: new Map(),
    totalWalkedEntries: 0,
    totalDecompressedBytes: 0
  };
  const walkResult = await walkArchiveDirectory(normalizedRoot, "", 0, walkState);
  if (!walkResult.ok) {
    return walkResult;
  }

  walkState.discoveredFiles.sort((left, right) =>
    compareCodePoints(left.relativePath, right.relativePath)
  );
  return okResult(walkState.discoveredFiles);
}

/** Builds one 30-byte ZIP Local File Header for `entry`. */
function buildLocalFileHeader(entry: PreparedZipEntry): Buffer {
  const localHeader = Buffer.alloc(30);
  localHeader.writeUInt32LE(ZIP_LOCAL_HEADER_SIGNATURE, 0);
  localHeader.writeUInt16LE(20, 4);
  localHeader.writeUInt16LE(ZIP_UTF8_EFS_FLAG, 6);
  localHeader.writeUInt16LE(entry.compressionMethod, 8);
  localHeader.writeUInt16LE(0, 10);
  localHeader.writeUInt16LE(0, 12);
  localHeader.writeUInt32LE(entry.crc32, 14);
  localHeader.writeUInt32LE(entry.compressedBytes.length, 18);
  localHeader.writeUInt32LE(entry.uncompressedSize, 22);
  localHeader.writeUInt16LE(entry.nameBytes.length, 26);
  localHeader.writeUInt16LE(0, 28);
  return localHeader;
}

/** Builds one 46-byte ZIP Central Directory File Header for `entry` at `localOffset`. */
function buildCentralDirectoryHeader(entry: PreparedZipEntry, localOffset: number): Buffer {
  const centralHeader = Buffer.alloc(46);
  centralHeader.writeUInt32LE(ZIP_CENTRAL_HEADER_SIGNATURE, 0);
  centralHeader.writeUInt16LE(20, 4);
  centralHeader.writeUInt16LE(20, 6);
  centralHeader.writeUInt16LE(ZIP_UTF8_EFS_FLAG, 8);
  centralHeader.writeUInt16LE(entry.compressionMethod, 10);
  centralHeader.writeUInt16LE(0, 12);
  centralHeader.writeUInt16LE(0, 14);
  centralHeader.writeUInt32LE(entry.crc32, 16);
  centralHeader.writeUInt32LE(entry.compressedBytes.length, 20);
  centralHeader.writeUInt32LE(entry.uncompressedSize, 24);
  centralHeader.writeUInt16LE(entry.nameBytes.length, 28);
  centralHeader.writeUInt16LE(0, 30);
  centralHeader.writeUInt16LE(0, 32);
  centralHeader.writeUInt16LE(0, 34);
  centralHeader.writeUInt16LE(0, 36);
  centralHeader.writeUInt32LE(0, 38);
  centralHeader.writeUInt32LE(localOffset, 42);
  return centralHeader;
}

/** Serializes prepared ZIP entries into a single canonical ZIP buffer with UTF-8 EFS flags. */
function serializeZipArchive(entries: readonly PreparedZipEntry[]): OrchestratorResult<Uint8Array> {
  const localParts: Buffer[] = [];
  const centralParts: Buffer[] = [];
  let localOffset = 0;

  for (const entry of entries) {
    const localHeader = buildLocalFileHeader(entry);
    const centralHeader = buildCentralDirectoryHeader(entry, localOffset);
    localParts.push(localHeader, entry.nameBytes, entry.compressedBytes);
    centralParts.push(centralHeader, entry.nameBytes);
    localOffset += localHeader.length + entry.nameBytes.length + entry.compressedBytes.length;
  }

  let centralDirectorySize = 0;
  for (const part of centralParts) {
    centralDirectorySize += part.length;
  }

  const endOfCentralDirectory = Buffer.alloc(22);
  endOfCentralDirectory.writeUInt32LE(ZIP_EOCD_SIGNATURE, 0);
  endOfCentralDirectory.writeUInt16LE(0, 4);
  endOfCentralDirectory.writeUInt16LE(0, 6);
  endOfCentralDirectory.writeUInt16LE(entries.length, 8);
  endOfCentralDirectory.writeUInt16LE(entries.length, 10);
  endOfCentralDirectory.writeUInt32LE(centralDirectorySize, 12);
  endOfCentralDirectory.writeUInt32LE(localOffset, 16);
  endOfCentralDirectory.writeUInt16LE(0, 20);

  const totalZipBytes = localOffset + centralDirectorySize + endOfCentralDirectory.length;
  if (totalZipBytes > MAX_ARCHIVE_COMPRESSED_BYTES) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Packed archive size exceeds MAX_ARCHIVE_COMPRESSED_BYTES (${MAX_ARCHIVE_COMPRESSED_BYTES}).`,
      false
    );
  }

  const combined = Buffer.concat([...localParts, ...centralParts, endOfCentralDirectory]);
  return okResult(new Uint8Array(combined.buffer, combined.byteOffset, combined.byteLength));
}

/**
 * Packs an unpacked Cut 1 scenario directory into canonical in-memory `.openhex` ZIP bytes
 * sorted strictly by UTF-16 code-point order with UTF-8 EFS flags and zero directory entries.
 *
 * Normalizes `scenarioDirectory` prior to `lstat`, rejects symlinks and Cut 1 limit violations,
 * and fails closed if any file changes size between discovery and read.
 *
 * @param scenarioDirectory - Local filesystem path to the unpacked scenario pack root.
 * @returns `.openhex` archive bytes on success, or `SCENARIO_ARCHIVE_ERROR` on limit/hygiene failure.
 */
export async function packScenarioDirToOpenHexBytes(
  scenarioDirectory: string
): Promise<OrchestratorResult<Uint8Array>> {
  if (typeof scenarioDirectory !== "string" || scenarioDirectory.trim().length === 0) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario directory path must be a non-empty string.",
      false
    );
  }

  const filesResult = await collectArchiveFiles(scenarioDirectory);
  if (!filesResult.ok) {
    return filesResult;
  }

  const preparedEntries: PreparedZipEntry[] = [];
  let actualTotalDecompressed = 0;

  for (const file of filesResult.value) {
    let rawBytes: Buffer;
    try {
      rawBytes = await fs.promises.readFile(file.absolutePath);
    } catch {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Failed to read scenario file "${file.relativePath}".`,
        false
      );
    }
    if (rawBytes.length !== file.expectedSize) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Scenario file "${file.relativePath}" changed size while packing.`,
        false
      );
    }
    if (rawBytes.length > MAX_SINGLE_FILE_BYTES) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Scenario file exceeds MAX_SINGLE_FILE_BYTES (${MAX_SINGLE_FILE_BYTES}).`,
        false
      );
    }
    actualTotalDecompressed += rawBytes.length;
    if (actualTotalDecompressed > MAX_TOTAL_DECOMPRESSED_BYTES) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Scenario pack exceeds MAX_TOTAL_DECOMPRESSED_BYTES (${MAX_TOTAL_DECOMPRESSED_BYTES}).`,
        false
      );
    }

    const crc32 = computeCrc32(rawBytes);
    const deflatedBytes = zlib.deflateRawSync(rawBytes);
    const useDeflate = deflatedBytes.length < rawBytes.length;

    preparedEntries.push({
      nameBytes: Buffer.from(file.relativePath, "utf8"),
      compressionMethod: useDeflate ? 8 : 0,
      crc32,
      compressedBytes: useDeflate ? deflatedBytes : rawBytes,
      uncompressedSize: rawBytes.length
    });
  }

  return serializeZipArchive(preparedEntries);
}
