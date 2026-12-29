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
