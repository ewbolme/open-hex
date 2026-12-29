/**
 * Offline unit tests for atomic `createNodeFsStorageAdapter` persistence,
 * staging-file cleanup, and cross-platform key hardening (`design.md` §2.3.4;
 * covers `G-5`, `INV-7`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { createNodeFsStorageAdapter } from "../dist/node/index.js";
import {
  createTemporaryDirectory,
  tryCreateDirectoryLink
} from "./test_env_helpers.js";

/** G-5 & INV-7: atomic Node FS storage round-trip, listing, and key hardening. */
describe("createNodeFsStorageAdapter atomic writes and path hardening (G-5, INV-7)", () => {
  /** Verifies atomic write/read/overwrite leaves zero .__openhex_tmp files, lists keys with/without prefix, and deletes idempotently. */
  test("performs atomic write/read/list/delete round-trips with zero staging leftovers and excludes .__openhex_tmp", async () => {
    const temporary = createTemporaryDirectory("storage-ok");
    try {
      const adapterResult = createNodeFsStorageAdapter(temporary.directoryPath);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;

      const missingRead = await storage.readBytes("sessions/missing.json");
      assert.equal(missingRead.ok, true);
      assert.equal(missingRead.value, null);

      const initialPayload = new TextEncoder().encode('{"turn":1}');
      const updatedPayload = new TextEncoder().encode('{"turn":2}');
      assert.equal((await storage.writeBytesAtomic("sessions/match_1.json", initialPayload)).ok, true);
      assert.equal((await storage.writeBytesAtomic("sessions/match_1.json", updatedPayload)).ok, true);
      assert.equal((await storage.writeBytesAtomic("sessions/notes.tmp", initialPayload)).ok, true);
      assert.equal((await storage.writeBytesAtomic("top_level.json", initialPayload)).ok, true);

      // Verify zero internal staging files remain on disk after atomic commits.
      const diskFilesBeforeOrphan = fs.readdirSync(path.join(temporary.directoryPath, "sessions"));
      assert.equal(diskFilesBeforeOrphan.some((name) => name.endsWith(".__openhex_tmp")), false);

      // Inject an orphan staging file to verify listKeys hides .__openhex_tmp while keeping *.tmp.
      fs.writeFileSync(
        path.join(temporary.directoryPath, "sessions", "orphan.123.abc.__openhex_tmp"),
        "staging"
      );

      const readBack = await storage.readBytes("sessions/match_1.json");
      assert.equal(readBack.ok, true);
      assert.deepEqual(Buffer.from(readBack.value), Buffer.from(updatedPayload));

      const prefixedKeys = await storage.listKeys("sessions/");
      assert.equal(prefixedKeys.ok, true);
      assert.equal(prefixedKeys.value.includes("sessions/match_1.json"), true);
      assert.equal(prefixedKeys.value.includes("sessions/notes.tmp"), true);
      assert.equal(prefixedKeys.value.includes("top_level.json"), false);
      assert.equal(prefixedKeys.value.some((key) => key.endsWith(".__openhex_tmp")), false);

      const allKeys = await storage.listKeys();
      assert.equal(allKeys.ok, true);
      assert.equal(allKeys.value.includes("top_level.json"), true);
      assert.equal(allKeys.value.includes("sessions/match_1.json"), true);

      assert.equal((await storage.deleteKey("sessions/match_1.json")).ok, true);
      assert.equal((await storage.deleteKey("sessions/match_1.json")).ok, true);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies traversal, drive letters, Windows reserved stems, trailing dots/spaces, staging suffix, and escaping links fail across write/read/delete. */
  test("rejects invalid, Windows-reserved, staging-suffix, and escaping-symlink keys across write, read, and delete", async () => {
    const temporary = createTemporaryDirectory("storage-hardening");
    try {
      const storageRoot = path.join(temporary.directoryPath, "root");
      const outsideDirectory = path.join(temporary.directoryPath, "outside");
      fs.mkdirSync(storageRoot, { recursive: true });
      fs.mkdirSync(outsideDirectory, { recursive: true });
      const createdSymlink = tryCreateDirectoryLink(outsideDirectory, path.join(storageRoot, "escape_dir"));

      const adapterResult = createNodeFsStorageAdapter(storageRoot);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;
      const sampleBytes = new TextEncoder().encode("test");

      const rejectedKeys = [
        "../escape.json",
        "nested/../escape.json",
        "/leading/slash.json",
        "back\\slash.json",
        "C:drive.json",
        "nul\0byte.json",
        "con.json",
        "NUL.save",
        "PRN",
        "AUX",
        "COM1.txt",
        "LPT9",
        "trailing_dot.",
        "trailing_space ",
        "forged.__openhex_tmp",
        ...(createdSymlink ? ["escape_dir/outside.json"] : [])
      ];

      for (const rejectedKey of rejectedKeys) {
        const writeResult = await storage.writeBytesAtomic(rejectedKey, sampleBytes);
        assert.equal(writeResult.ok, false, `writeBytesAtomic ${JSON.stringify(rejectedKey)}`);
        assert.equal(writeResult.error.code, "STORAGE_IO_ERROR", rejectedKey);

        const readResult = await storage.readBytes(rejectedKey);
        assert.equal(readResult.ok, false, `readBytes ${JSON.stringify(rejectedKey)}`);
        assert.equal(readResult.error.code, "STORAGE_IO_ERROR", rejectedKey);

        const deleteResult = await storage.deleteKey(rejectedKey);
        assert.equal(deleteResult.ok, false, `deleteKey ${JSON.stringify(rejectedKey)}`);
        assert.equal(deleteResult.error.code, "STORAGE_IO_ERROR", rejectedKey);
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** Code Critic regressions: space-before-dot Windows stems, ..-prefixed keys, and trailing-slash symlink roots. */
describe("Node FS storage adapter Code Critic regressions (CODE-049, CODE-050, CODE-056)", () => {
  /** CODE-049: Verifies space-before-dot Windows reserved device stems fail across write/read/delete while safe stems pass. */
  test("rejects space-before-dot Windows reserved device stems across write, read, and delete while allowing safe stems", async () => {
    const temporary = createTemporaryDirectory("storage-code049");
    try {
      const adapterResult = createNodeFsStorageAdapter(temporary.directoryPath);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;
      const sampleBytes = new TextEncoder().encode("payload");

      for (const reservedKey of ["CON .json", "NUL .save"]) {
        const writeResult = await storage.writeBytesAtomic(reservedKey, sampleBytes);
        assert.equal(writeResult.ok, false, `write ${reservedKey}`);
        assert.equal(writeResult.error.code, "STORAGE_IO_ERROR", reservedKey);

        const readResult = await storage.readBytes(reservedKey);
        assert.equal(readResult.ok, false, `read ${reservedKey}`);
        assert.equal(readResult.error.code, "STORAGE_IO_ERROR", reservedKey);

        const deleteResult = await storage.deleteKey(reservedKey);
        assert.equal(deleteResult.ok, false, `delete ${reservedKey}`);
        assert.equal(deleteResult.error.code, "STORAGE_IO_ERROR", reservedKey);
      }

      assert.equal((await storage.writeBytesAtomic("con_notes.json", sampleBytes)).ok, true);
      const neighborRead = await storage.readBytes("con_notes.json");
      assert.equal(neighborRead.ok, true);
      assert.deepEqual(Buffer.from(neighborRead.value), Buffer.from(sampleBytes));
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-050: Verifies valid ..-prefixed keys succeed across write/read/list/delete while ../ traversal stays blocked. */
  test("supports valid ..-prefixed storage keys across write, read, list, and delete while rejecting parent traversal", async () => {
    const temporary = createTemporaryDirectory("storage-code050");
    try {
      const adapterResult = createNodeFsStorageAdapter(temporary.directoryPath);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;
      const payload = new TextEncoder().encode('{"cached":true}');

      assert.equal((await storage.writeBytesAtomic("..cache/state.json", payload)).ok, true);
      const readResult = await storage.readBytes("..cache/state.json");
      assert.equal(readResult.ok, true);
      assert.deepEqual(Buffer.from(readResult.value), Buffer.from(payload));

      const listedKeys = await storage.listKeys("..cache/");
      assert.equal(listedKeys.ok, true);
      assert.equal(listedKeys.value.includes("..cache/state.json"), true);

      assert.equal((await storage.deleteKey("..cache/state.json")).ok, true);

      const traversalResult = await storage.writeBytesAtomic("../escape.json", payload);
      assert.equal(traversalResult.ok, false);
      assert.equal(traversalResult.error.code, "STORAGE_IO_ERROR");
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-056: Verifies symlinked root directories with trailing separators or /. fail closed when OS permits links. */
  test("rejects trailing-slash symlinked storage root directories while accepting trailing-slash regular roots", () => {
    const temporary = createTemporaryDirectory("storage-code056");
    try {
      const realTarget = path.join(temporary.directoryPath, "real_root");
      const linkedRoot = path.join(temporary.directoryPath, "linked_root");
      fs.mkdirSync(realTarget, { recursive: true });

      const regularWithSlash = createNodeFsStorageAdapter(`${realTarget}${path.sep}`);
      assert.equal(regularWithSlash.ok, true);

      if (tryCreateDirectoryLink(realTarget, linkedRoot)) {
        for (const variantRoot of [`${linkedRoot}${path.sep}`, `${linkedRoot}${path.sep}.`]) {
          const symlinkResult = createNodeFsStorageAdapter(variantRoot);
          assert.equal(symlinkResult.ok, false, variantRoot);
          assert.equal(symlinkResult.error.code, "STORAGE_IO_ERROR", variantRoot);
        }
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** Compares two filesystem paths canonically across POSIX and Windows case rules. */
function storagePathsEqual(leftPath, rightPath) {
  const resolvedLeft = path.resolve(String(leftPath));
  const resolvedRight = path.resolve(String(rightPath));
  if (process.platform === "win32") {
    return resolvedLeft.toLowerCase() === resolvedRight.toLowerCase();
  }
  return resolvedLeft === resolvedRight;
}

/** Repair Round 2 regressions (G-5, INV-7, CODE-010, CODE-011, CODE-023): non-regular reads, directory fsync codes, and listKeys lstat errors. */
describe("Node FS storage adapter Repair Round 2 regressions (CODE-010, CODE-011, CODE-023)", () => {
  /** CODE-010: Verifies non-regular FIFO entries fail closed with STORAGE_IO_ERROR prior to readFile while regular files read cleanly. */
  test("rejects non-regular FIFO storage entries without calling readFile while regular files read cleanly", async () => {
    const temporary = createTemporaryDirectory("storage-code010");
    try {
      const canonicalRoot = fs.realpathSync(temporary.directoryPath);
      const adapterResult = createNodeFsStorageAdapter(canonicalRoot);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;
      const regularPayload = new TextEncoder().encode('{"regular":true}');

      assert.equal((await storage.writeBytesAtomic("fifo_target.json", regularPayload)).ok, true);
      assert.equal((await storage.writeBytesAtomic("regular_neighbor.json", regularPayload)).ok, true);

      const fifoTargetPath = path.join(canonicalRoot, "fifo_target.json");
      const originalLstatSync = fs.lstatSync;
      const originalReadFile = fs.promises.readFile;
      let readFileAttempted = false;

      fs.lstatSync = function wrappedLstatSync(candidatePath, ...additionalArguments) {
        if (storagePathsEqual(candidatePath, fifoTargetPath)) {
          return {
            isSymbolicLink: () => false,
            isDirectory: () => false,
            isFile: () => false,
            isFIFO: () => true
          };
        }
        return originalLstatSync.call(this, candidatePath, ...additionalArguments);
      };
      fs.promises.readFile = function wrappedReadFile(candidatePath, ...additionalArguments) {
        if (storagePathsEqual(candidatePath, fifoTargetPath)) {
          readFileAttempted = true;
        }
        return originalReadFile.call(this, candidatePath, ...additionalArguments);
      };

      try {
        const fifoRead = await storage.readBytes("fifo_target.json");
        assert.equal(fifoRead.ok, false);
        assert.equal(fifoRead.error.code, "STORAGE_IO_ERROR");
        assert.equal(readFileAttempted, false);

        const neighborRead = await storage.readBytes("regular_neighbor.json");
        assert.equal(neighborRead.ok, true);
        assert.deepEqual(Buffer.from(neighborRead.value), Buffer.from(regularPayload));
      } finally {
        fs.lstatSync = originalLstatSync;
        fs.promises.readFile = originalReadFile;
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-011: Verifies directory fsync rejects non-allowlisted EIO with STORAGE_IO_ERROR while allowing EINVAL and ENOTSUP. */
  test("fails atomic writes on non-allowlisted directory fsync EIO while allowing EINVAL and ENOTSUP", async () => {
    const temporary = createTemporaryDirectory("storage-code011");
    try {
      const canonicalRoot = fs.realpathSync(temporary.directoryPath);
      const adapterResult = createNodeFsStorageAdapter(canonicalRoot);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;
      const payload = new TextEncoder().encode('{"durable":true}');

      const originalOpen = fs.promises.open;
      let injectedSyncErrorCode = "EIO";
      fs.promises.open = async function wrappedOpen(candidatePath, flags, ...additionalArguments) {
        if (flags === "r" && storagePathsEqual(candidatePath, canonicalRoot)) {
          const codeToThrow = injectedSyncErrorCode;
          return {
            async sync() {
              const syncError = new Error(`mock directory sync ${codeToThrow}`);
              syncError.code = codeToThrow;
              throw syncError;
            },
            async close() {}
          };
        }
        return await originalOpen.call(this, candidatePath, flags, ...additionalArguments);
      };

      try {
        injectedSyncErrorCode = "EIO";
        const ioFaultWrite = await storage.writeBytesAtomic("io_fault.json", payload);
        assert.equal(ioFaultWrite.ok, false);
        assert.equal(ioFaultWrite.error.code, "STORAGE_IO_ERROR");

        for (const allowlistedCode of ["EINVAL", "ENOTSUP"]) {
          injectedSyncErrorCode = allowlistedCode;
          const allowlistedWrite = await storage.writeBytesAtomic(
            `allowlisted_${allowlistedCode.toLowerCase()}.json`,
            payload
          );
          assert.equal(allowlistedWrite.ok, true, allowlistedCode);
        }
      } finally {
        fs.promises.open = originalOpen;
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-023: Verifies listKeys fails closed on EACCES lstat errors while skipping disappeared ENOENT entries. */
  test("fails listKeys closed on EACCES lstat error while skipping disappeared ENOENT entries", async () => {
    const temporary = createTemporaryDirectory("storage-code023");
    try {
      const canonicalRoot = fs.realpathSync(temporary.directoryPath);
      const adapterResult = createNodeFsStorageAdapter(canonicalRoot);
      assert.equal(adapterResult.ok, true);
      const storage = adapterResult.value;
      const payload = new TextEncoder().encode('{"listed":true}');

      assert.equal((await storage.writeBytesAtomic("persisted.json", payload)).ok, true);
      assert.equal((await storage.writeBytesAtomic("healthy.json", payload)).ok, true);

      const persistedPath = path.join(canonicalRoot, "persisted.json");
      const originalLstatSync = fs.lstatSync;
      let injectedLstatCode = "EACCES";

      fs.lstatSync = function wrappedLstatSync(candidatePath, ...additionalArguments) {
        if (storagePathsEqual(candidatePath, persistedPath)) {
          const statError = new Error(`mock lstat ${injectedLstatCode}`);
          statError.code = injectedLstatCode;
          throw statError;
        }
        return originalLstatSync.call(this, candidatePath, ...additionalArguments);
      };

      try {
        injectedLstatCode = "EACCES";
        const permissionDeniedList = await storage.listKeys();
        assert.equal(permissionDeniedList.ok, false);
        assert.equal(permissionDeniedList.error.code, "STORAGE_IO_ERROR");

        injectedLstatCode = "ENOENT";
        const disappearedFileList = await storage.listKeys();
        assert.equal(disappearedFileList.ok, true);
        assert.equal(disappearedFileList.value.includes("healthy.json"), true);
        assert.equal(disappearedFileList.value.includes("persisted.json"), false);
      } finally {
        fs.lstatSync = originalLstatSync;
      }
    } finally {
      temporary.cleanup();
    }
  });
});
