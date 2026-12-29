/**
 * Offline unit and integration tests for `packScenarioDirToOpenHexBytes` and
 * `GET /api/scenario.openhex` directory-mode packing, Cut 1 limits, coalescing,
 * and real `open-hex-stdio-host` loading (`design.md` §2.3.3; covers `G-4`, `INV-6`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import {
  createStdioEngineTransport,
  packScenarioDirToOpenHexBytes,
  startLocalLauncherServer
} from "../dist/node/index.js";
import {
  DEFAULT_MATCH_SEED,
  writeMinimalLandScenarioDirectory
} from "./scenario_fixtures.js";
import {
  allocateLoopbackPort,
  createTemporaryDirectory,
  resolveBuiltStdioHostBinary,
  sendRawHttpRequest,
  tryCreateDirectoryLink
} from "./test_env_helpers.js";

/** Parses ZIP entries from the Central Directory (via EOCD), supporting Data Descriptors safely. */
function parseZipCentralDirectoryEntries(zipBytes) {
  const buffer = Buffer.from(zipBytes);
  let eocdOffset = -1;
  for (let offset = buffer.length - 22; offset >= Math.max(0, buffer.length - 65_557); offset -= 1) {
    if (buffer.readUInt32LE(offset) === 0x06054b50) {
      eocdOffset = offset;
      break;
    }
  }
  assert.ok(eocdOffset >= 0, "Expected ZIP End of Central Directory record");
  const entryCount = buffer.readUInt16LE(eocdOffset + 10);
  const centralDirectoryOffset = buffer.readUInt32LE(eocdOffset + 16);

  const entries = [];
  let cursor = centralDirectoryOffset;
  for (let i = 0; i < entryCount; i += 1) {
    assert.equal(buffer.readUInt32LE(cursor), 0x02014b50, "Expected Central Directory header");
    const flags = buffer.readUInt16LE(cursor + 8);
    const fileNameLength = buffer.readUInt16LE(cursor + 28);
    const extraLength = buffer.readUInt16LE(cursor + 30);
    const commentLength = buffer.readUInt16LE(cursor + 32);
    const nameStart = cursor + 46;
    const name = buffer.subarray(nameStart, nameStart + fileNameLength).toString("utf8");
    entries.push({ name, flags });
    cursor = nameStart + fileNameLength + extraLength + commentLength;
  }
  return entries;
}

/** G-4 & INV-6: canonical ZIP emission, real engine round-trip, and Cut 1 containment limits. */
describe("packScenarioDirToOpenHexBytes canonical emission and Cut 1 limits (G-4, INV-6)", () => {
  /** Verifies canonical code-point order, UTF-8 EFS flag, clean paths, and real open-hex-stdio-host loading. */
  test("packs minimal scenario dir with UTF-8 flag and canonical order and loads directly into open-hex-stdio-host", async () => {
    const temporary = createTemporaryDirectory("zip-roundtrip");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const packedResult = await packScenarioDirToOpenHexBytes(scenarioDirectory);
      assert.equal(packedResult.ok, true);

      const entries = parseZipCentralDirectoryEntries(packedResult.value);
      assert.ok(entries.length >= 10);
      const entryNames = entries.map((entry) => entry.name);
      const sortedNames = [...entryNames].sort((left, right) => (left < right ? -1 : left > right ? 1 : 0));
      assert.deepEqual(entryNames, sortedNames);
      for (const entry of entries) {
        assert.equal((entry.flags & 0x0800) !== 0, true, `UTF-8 flag set on ${entry.name}`);
        assert.equal(entry.name.startsWith("./"), false);
        assert.equal(entry.name.endsWith("/"), false);
        assert.equal(entry.name.includes("\\"), false);
      }

      const transportResult = await createStdioEngineTransport({ engineBin: resolveBuiltStdioHostBinary() });
      assert.equal(transportResult.ok, true);
      try {
        const initResult = await transportResult.value.initMatch(
          {
            kind: "open_hex_archive_base64",
            openhex_base64: Buffer.from(packedResult.value).toString("base64")
          },
          DEFAULT_MATCH_SEED
        );
        assert.equal(initResult.ok, true);
        assert.equal(initResult.value.active_power, "uk");
      } finally {
        await transportResult.value.shutdown();
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies inclusive Cut 1 limits (1024 entries and 32 path segments) pack cleanly. */
  test("accepts exact inclusive Cut 1 boundaries of 1024 entries and 32 path segments", async () => {
    const temporary = createTemporaryDirectory("zip-inclusive-bounds");
    try {
      const exactEntriesDirectory = path.join(temporary.directoryPath, "exact_1024");
      fs.mkdirSync(exactEntriesDirectory, { recursive: true });
      for (let i = 0; i < 1024; i += 1) {
        fs.writeFileSync(path.join(exactEntriesDirectory, `f_${i}.txt`), "x");
      }
      const exactEntriesResult = await packScenarioDirToOpenHexBytes(exactEntriesDirectory);
      assert.equal(exactEntriesResult.ok, true);

      const exactDepthDirectory = path.join(temporary.directoryPath, "exact_32_segments");
      let nestedPath = exactDepthDirectory;
      for (let i = 0; i < 31; i += 1) {
        nestedPath = path.join(nestedPath, "d");
      }
      fs.mkdirSync(nestedPath, { recursive: true });
      fs.writeFileSync(path.join(nestedPath, "leaf.json"), "{}");
      const exactDepthResult = await packScenarioDirToOpenHexBytes(exactDepthDirectory);
      assert.equal(exactDepthResult.ok, true);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies Cut 1 limit and hygiene violations fail closed with SCENARIO_ARCHIVE_ERROR. */
  test("rejects combined file+dir entry overflow, depth > 32, path > 1024 bytes, forbidden chars, and symlinks", async () => {
    const temporary = createTemporaryDirectory("zip-limits");
    try {
      const limitCases = [
        {
          label: "1025 regular files",
          setup(rootDirectory) {
            for (let i = 0; i < 1025; i += 1) {
              fs.writeFileSync(path.join(rootDirectory, `f_${i}.txt`), "x");
            }
          }
        },
        {
          label: "513 subdirs + 512 files = 1025 combined entries",
          setup(rootDirectory) {
            for (let i = 0; i < 513; i += 1) {
              fs.mkdirSync(path.join(rootDirectory, `sub_${i}`), { recursive: true });
            }
            for (let i = 0; i < 512; i += 1) {
              fs.writeFileSync(path.join(rootDirectory, `sub_${i}`, "leaf.txt"), "x");
            }
          }
        },
        {
          label: "33 path segments exceeding MAX_REL_PATH_SEGMENTS",
          setup(rootDirectory) {
            let nested = rootDirectory;
            for (let i = 0; i < 32; i += 1) {
              nested = path.join(nested, "d");
            }
            fs.mkdirSync(nested, { recursive: true });
            fs.writeFileSync(path.join(nested, "leaf.json"), "{}");
          }
        },
        {
          label: "relative path exceeding 1024 UTF-8 bytes",
          setup(rootDirectory) {
            let nested = rootDirectory;
            const segment = "a".repeat(120);
            for (let i = 0; i < 9; i += 1) {
              nested = path.join(nested, segment);
            }
            fs.mkdirSync(nested, { recursive: true });
            fs.writeFileSync(path.join(nested, "tail.json"), "{}");
          }
        },
        {
          label: "Unicode Bidi override in filename",
          setup(rootDirectory) {
            fs.writeFileSync(path.join(rootDirectory, "bad\u202ename.json"), "{}");
          }
        },
        {
          label: "Unicode BOM in filename",
          setup(rootDirectory) {
            fs.writeFileSync(path.join(rootDirectory, "\uFEFFbom.json"), "{}");
          }
        },
        {
          label: "Unicode zero-width space in filename",
          setup(rootDirectory) {
            fs.writeFileSync(path.join(rootDirectory, "zero\u200Bwidth.json"), "{}");
          }
        }
      ];

      for (let i = 0; i < limitCases.length; i += 1) {
        const limitCase = limitCases[i];
        const caseDirectory = path.join(temporary.directoryPath, `case_${i}`);
        fs.mkdirSync(caseDirectory, { recursive: true });
        limitCase.setup(caseDirectory);
        const packResult = await packScenarioDirToOpenHexBytes(caseDirectory);
        assert.equal(packResult.ok, false, limitCase.label);
        assert.equal(packResult.error.code, "SCENARIO_ARCHIVE_ERROR", limitCase.label);
      }

      const symlinkTarget = path.join(temporary.directoryPath, "symlink_target");
      fs.mkdirSync(symlinkTarget, { recursive: true });
      const childLinkDirectory = path.join(temporary.directoryPath, "child_link_directory");
      fs.mkdirSync(childLinkDirectory, { recursive: true });
      if (tryCreateDirectoryLink(symlinkTarget, path.join(childLinkDirectory, "linked"))) {
        const childLinkResult = await packScenarioDirToOpenHexBytes(childLinkDirectory);
        assert.equal(childLinkResult.ok, false);
        assert.equal(childLinkResult.error.code, "SCENARIO_ARCHIVE_ERROR");
      }
      const rootLinkPath = path.join(temporary.directoryPath, "root_link");
      if (tryCreateDirectoryLink(symlinkTarget, rootLinkPath)) {
        const rootLinkResult = await packScenarioDirToOpenHexBytes(rootLinkPath);
        assert.equal(rootLinkResult.ok, false);
        assert.equal(rootLinkResult.error.code, "SCENARIO_ARCHIVE_ERROR");
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** G-4 & INV-6: GET /api/scenario.openhex directory-mode coalescing and rejected-promise eviction. */
describe("GET /api/scenario.openhex coalescing and error cache eviction (G-4, INV-6)", () => {
  /** Verifies concurrent requests coalesce cleanly, HEAD omits body, POST returns 405, and failed packs evict from cache. */
  test("evicts failed directory-pack promises from cache and serves coalesced concurrent GET and HEAD requests", async () => {
    const temporary = createTemporaryDirectory("zip-endpoint");
    try {
      const scenarioDirectory = path.join(temporary.directoryPath, "recoverable_scenario");
      fs.mkdirSync(scenarioDirectory, { recursive: true });
      const forbiddenFile = path.join(scenarioDirectory, "bad\u202ename.json");
      fs.writeFileSync(forbiddenFile, "{}", "utf8");

      const port = await allocateLoopbackPort();
      const launcher = await startLocalLauncherServer({ port, scenarioDir: scenarioDirectory });
      assert.equal(launcher.ok, true);
      try {
        const validHost = { Host: `127.0.0.1:${port}` };
        const failedResponse = await sendRawHttpRequest(port, { path: "/api/scenario.openhex", headers: validHost });
        assert.ok(failedResponse.status >= 400);

        fs.rmSync(forbiddenFile, { force: true });
        writeMinimalLandScenarioDirectory(scenarioDirectory);

        const [firstConcurrent, secondConcurrent] = await Promise.all([
          sendRawHttpRequest(port, { path: "/api/scenario.openhex", headers: validHost }),
          sendRawHttpRequest(port, { path: "/api/scenario.openhex", headers: validHost })
        ]);
        assert.equal(firstConcurrent.status, 200);
        assert.equal(secondConcurrent.status, 200);
        assert.equal(firstConcurrent.headers["content-type"], "application/octet-stream");
        assert.deepEqual(firstConcurrent.bodyBuffer, secondConcurrent.bodyBuffer);
        assert.equal(firstConcurrent.bodyBuffer.subarray(0, 4).toString("binary"), "PK\x03\x04");

        const headResponse = await sendRawHttpRequest(port, { method: "HEAD", path: "/api/scenario.openhex", headers: validHost });
        assert.equal(headResponse.status, 200);
        assert.equal(headResponse.bodyBuffer.length, 0);

        const postResponse = await sendRawHttpRequest(port, { method: "POST", path: "/api/scenario.openhex", headers: validHost });
        assert.equal(postResponse.status, 405);
      } finally {
        await launcher.value.close();
      }
    } finally {
      temporary.cleanup();
    }
  });
});

/** Code Critic regression: trailing-slash symlinked scenario root directory rejection. */
describe("Scenario ZIP packer Code Critic regressions (CODE-056)", () => {
  /** CODE-056: Verifies symlinked scenario roots with trailing separators or /. fail closed with SCENARIO_ARCHIVE_ERROR. */
  test("rejects trailing-slash symlinked scenario root directories while packing trailing-slash regular roots", async () => {
    const temporary = createTemporaryDirectory("zip-code056");
    try {
      const realScenarioDirectory = writeMinimalLandScenarioDirectory(
        path.join(temporary.directoryPath, "real_scenario")
      );
      const linkedScenarioRoot = path.join(temporary.directoryPath, "linked_scenario");

      const regularPacked = await packScenarioDirToOpenHexBytes(`${realScenarioDirectory}${path.sep}`);
      assert.equal(regularPacked.ok, true);

      if (tryCreateDirectoryLink(realScenarioDirectory, linkedScenarioRoot)) {
        for (const variantPath of [`${linkedScenarioRoot}${path.sep}`, `${linkedScenarioRoot}${path.sep}.`]) {
          const linkedResult = await packScenarioDirToOpenHexBytes(variantPath);
          assert.equal(linkedResult.ok, false, variantPath);
          assert.equal(linkedResult.error.code, "SCENARIO_ARCHIVE_ERROR", variantPath);
        }
      }
    } finally {
      temporary.cleanup();
    }
  });
});
