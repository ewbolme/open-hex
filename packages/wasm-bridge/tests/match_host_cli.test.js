/**
 * The command-line program of `@open-hex/llm-orchestrator` over `open-hex-match-host`, the native
 * program with the full rules (design §2.3.5, §4.3.1). It builds the host itself.
 */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";
import {
  LEGAL_UK_GROUND_MOVE_ACTION,
  writeMinimalLandScenarioDirectory
} from "../../llm-orchestrator/tests/scenario_fixtures.js";
import {
  createTemporaryDirectory,
  invokeCapturedCli
} from "../../llm-orchestrator/tests/test_env_helpers.js";

const WORKSPACE_ROOT = fileURLToPath(new URL("../../..", import.meta.url));

/** Builds the host and returns the path of the program, wherever Cargo puts it. */
function buildMatchHost() {
  const build = spawnSync(
    "cargo",
    [
      ...["build", "-p", "wasm_bridge", "--features", "match-host"],
      ...["--locked", "--offline", "--message-format", "json"]
    ],
    { cwd: WORKSPACE_ROOT, encoding: "utf8", maxBuffer: 2 ** 26 }
  );
  assert.equal(build.status, 0, build.error?.message ?? build.stderr);
  const artifacts = build.stdout.split("\n").filter(Boolean).map((line) => JSON.parse(line));
  return artifacts.find(({ target }) => target?.name === "open-hex-match-host").executable;
}

/** Runs one subcommand with the host, which must succeed, and returns its JSON output. */
async function runCommand(engineBin, commandLine) {
  const command = await invokeCapturedCli([...commandLine, "--engine-bin", engineBin, "--json"]);
  assert.equal(command.exitCode, 0, command.stderrText);
  return JSON.parse(command.stdoutText);
}

/** Design §2.3.5: the command line with the full rules. */
describe("the command-line program over open-hex-match-host", () => {
  let engineBin;
  let temporary;
  let sessionPath;

  /** Builds the host and writes the scenario. */
  before(() => {
    engineBin = buildMatchHost();
    temporary = createTemporaryDirectory("match-host");
    writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
    sessionPath = path.join(temporary.directoryPath, "match.session.json");
  });

  /** Removes the scenario and the session. */
  after(() => temporary?.cleanup());

  /** Reads the newest state hash that the session file holds. */
  function lastSavedStateHash() {
    return JSON.parse(fs.readFileSync(sessionPath, "utf8")).checkpoints.at(-1).stateHash;
  }

  /** The Node program asks the host for this before it starts a match. */
  test("the host prints the version of the generated types", () => {
    const host = spawnSync(engineBin, ["--abi-version"], { encoding: "utf8" });
    assert.equal(host.stdout.trim(), PROTOCOL_ABI_VERSION);
  });

  /** Each part starts the host anew and reaches the hash that the part before it has saved. */
  test("a session is run, resumed with step and replayed with equal state hashes", async () => {
    const scenarioPath = path.join(temporary.directoryPath, "scenario");
    const played = await runCommand(engineBin, [
      ...["run", "--scenario", scenarioPath, "--session", sessionPath],
      ...["--mode", "mock", "--turns", "2"]
    ]);
    assert.equal(played.turnsCompleted, 2);
    assert.equal(lastSavedStateHash(), played.finalStateHash);

    const resume = ["step", "--session", sessionPath];
    const britishOrder = JSON.stringify(LEGAL_UK_GROUND_MOVE_ACTION);
    await runCommand(engineBin, [...resume, "--action-json", britishOrder, "--end-turn"]);
    await runCommand(engineBin, [...resume, "--run-llm-turn", "--mode", "mock"]);
    const resumedStateHash = lastSavedStateHash();
    assert.notEqual(resumedStateHash, played.finalStateHash);

    const replayed = await runCommand(engineBin, ["replay", "--session", sessionPath]);
    assert.equal(replayed.checkpointsVerified, 4);
    assert.equal(replayed.state_hash, resumedStateHash);
  });
});
