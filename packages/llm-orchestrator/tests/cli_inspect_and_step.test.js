/**
 * Offline integration tests for `open-hex-cli inspect` and `open-hex-cli step`
 * over real `open-hex-stdio-host` (`design.md` §2.3.5; covers `G-6`, `INV-1`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import {
  ILLEGAL_UK_GROUND_MOVE_ACTION,
  LEGAL_UK_GROUND_MOVE_ACTION,
  writeMinimalLandScenarioDirectory
} from "./scenario_fixtures.js";
import {
  assertNoSecretLeaked,
  createTemporaryDirectory,
  invokeCapturedCli,
  resolveBuiltStdioHostBinary
} from "./test_env_helpers.js";

/** G-6 & INV-1: player-visible inspect output and session inspection with zero FoW leakage. */
describe("open-hex-cli inspect over real open-hex-stdio-host (G-6, INV-1)", () => {
  /** Verifies inspect prints player-visible FowView in plain and --json modes with zero hidden enemy leakage. */
  test("inspect outputs player-visible FowView fields in plain and --json modes without leaking hidden enemies", async () => {
    const temporary = createTemporaryDirectory("cli-inspect");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const engineBin = resolveBuiltStdioHostBinary();

      const plainRun = await invokeCapturedCli([
        "inspect", "--scenario", scenarioDirectory, "--side", "allies", "--engine-bin", engineBin
      ]);
      assert.equal(plainRun.exitCode, 0);
      assert.equal(plainRun.stdoutText.includes("state_hash"), true);
      assert.equal(plainRun.stdoutText.includes("visible hexes"), true);
      assert.equal(plainRun.stdoutText.includes("uk_inf_1"), true);
      assert.equal(plainRun.stdoutText.includes("allies"), true);
      assert.equal(plainRun.stdoutText.includes("uk"), true);
      assertNoSecretLeaked("inspect plain output", plainRun.stdoutText, ["ger_arm_1"]);

      const jsonRun = await invokeCapturedCli([
        "inspect", "--scenario", scenarioDirectory, "--side", "allies", "--engine-bin", engineBin, "--json"
      ]);
      assert.equal(jsonRun.exitCode, 0);
      assertNoSecretLeaked("inspect JSON output", jsonRun.stdoutText, ["ger_arm_1"]);
      const parsed = JSON.parse(jsonRun.stdoutText);
      const fowView = parsed.fowView ?? parsed.view ?? parsed;
      const stateHash = parsed.state_hash ?? parsed.stateHash ?? "";
      assert.equal(fowView.viewing_side, "allies");
      assert.equal(fowView.active_power, "uk");
      assert.ok(fowView.friendly_ground_units.uk_inf_1);
      assert.match(String(stateHash), /^[0-9a-f]{64}$/);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies inspect --session replays saved state and reflects prior committed unit movement. */
  test("inspect --session replays persisted actions and outputs updated unit position", async () => {
    const temporary = createTemporaryDirectory("cli-inspect-session");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const sessionPath = path.join(temporary.directoryPath, "moved.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      const stepRun = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", sessionPath,
        "--action-json", JSON.stringify(LEGAL_UK_GROUND_MOVE_ACTION), "--engine-bin", engineBin
      ]);
      assert.equal(stepRun.exitCode, 0);

      const inspectRun = await invokeCapturedCli([
        "inspect", "--session", sessionPath, "--side", "allies", "--engine-bin", engineBin, "--json"
      ]);
      assert.equal(inspectRun.exitCode, 0);
      const parsed = JSON.parse(inspectRun.stdoutText);
      const fowView = parsed.fowView ?? parsed.view ?? parsed;
      assert.deepEqual(fowView.friendly_ground_units.uk_inf_1.location.coord, { x: 2, y: 1 });
    } finally {
      temporary.cleanup();
    }
  });
});

/** G-6 & INV-1: step legal moves, zero-write error isolation, action-file, end-turn, and --run-llm-turn. */
describe("open-hex-cli step mutations, zero-write guards, and --run-llm-turn (G-6, INV-1)", () => {
  /** Verifies legal move mutates replayStream and stateHash while illegal move and mid-turn LLM exit 2 with zero disk writes. */
  test("applies legal --action-json and leaves session unchanged on illegal move or mid-turn --run-llm-turn Exit 2", async () => {
    const temporary = createTemporaryDirectory("cli-step-guards");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const sessionPath = path.join(temporary.directoryPath, "match.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      const legalRun = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", sessionPath,
        "--action-json", JSON.stringify(LEGAL_UK_GROUND_MOVE_ACTION), "--engine-bin", engineBin
      ]);
      assert.equal(legalRun.exitCode, 0);
      const savedBeforeError = fs.readFileSync(sessionPath, "utf8");
      const parsedSession = JSON.parse(savedBeforeError);
      assert.equal(parsedSession.hasUncommittedHumanActions, true);
      assert.equal(parsedSession.replayStream.length, 1);
      assert.deepEqual(parsedSession.replayStream[0].action, LEGAL_UK_GROUND_MOVE_ACTION);
      assert.notEqual(parsedSession.checkpoints[0].stateHash, parsedSession.initialStateHash);

      const illegalRun = await invokeCapturedCli([
        "step", "--session", sessionPath,
        "--action-json", JSON.stringify(ILLEGAL_UK_GROUND_MOVE_ACTION), "--engine-bin", engineBin
      ]);
      assert.equal(illegalRun.exitCode, 2);
      assert.equal(fs.readFileSync(sessionPath, "utf8"), savedBeforeError);

      const midTurnLlmRun = await invokeCapturedCli([
        "step", "--session", sessionPath, "--run-llm-turn", "--mode", "mock", "--engine-bin", engineBin
      ]);
      assert.equal(midTurnLlmRun.exitCode, 2);
      assert.equal(fs.readFileSync(sessionPath, "utf8"), savedBeforeError);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies --action-file and paired --action-json --end-turn commit cleanly and clear hasUncommittedHumanActions. */
  test("supports --action-file and paired --action-json with --end-turn cleanly", async () => {
    const temporary = createTemporaryDirectory("cli-step-file-end");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const actionFilePath = path.join(temporary.directoryPath, "move.json");
      const sessionPath = path.join(temporary.directoryPath, "pair.session.json");
      fs.writeFileSync(actionFilePath, JSON.stringify(LEGAL_UK_GROUND_MOVE_ACTION), "utf8");
      const engineBin = resolveBuiltStdioHostBinary();

      const pairedRun = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", sessionPath,
        "--action-file", actionFilePath, "--end-turn", "--engine-bin", engineBin
      ]);
      assert.equal(pairedRun.exitCode, 0);
      const parsedSession = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
      assert.equal(parsedSession.hasUncommittedHumanActions, false);
      assert.equal(parsedSession.replayStream.length, 2);
      assert.equal(parsedSession.replayStream[1].kind, "end_turn");
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies --run-llm-turn advances turn state, appends telemetry/checkpoints, and subsequent step preserves prior dispatches. */
  test("executes --run-llm-turn advancing Germany to UK Turn 2 and preserves telemetry across later human step", async () => {
    const temporary = createTemporaryDirectory("cli-step-llm");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const sessionPath = path.join(temporary.directoryPath, "llm.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      assert.equal(
        (await invokeCapturedCli(["step", "--scenario", scenarioDirectory, "--session", sessionPath, "--end-turn", "--engine-bin", engineBin])).exitCode,
        0
      );
      const beforeLlm = JSON.parse(fs.readFileSync(sessionPath, "utf8"));

      const llmTurnRun = await invokeCapturedCli([
        "step", "--session", sessionPath, "--run-llm-turn", "--mode", "mock", "--engine-bin", engineBin
      ]);
      assert.equal(llmTurnRun.exitCode, 0);
      const afterLlm = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
      assert.ok(afterLlm.replayStream.length > beforeLlm.replayStream.length);
      assert.equal(afterLlm.replayStream[afterLlm.replayStream.length - 1].kind, "end_turn");
      assert.ok(afterLlm.checkpoints.length > beforeLlm.checkpoints.length);
      assert.ok(afterLlm.roleTelemetry.length > 0);

      const inspectAfterLlm = await invokeCapturedCli([
        "inspect", "--session", sessionPath, "--side", "allies", "--engine-bin", engineBin, "--json"
      ]);
      assert.equal(inspectAfterLlm.exitCode, 0);
      const fowAfterLlm = JSON.parse(inspectAfterLlm.stdoutText);
      const view = fowAfterLlm.fowView ?? fowAfterLlm.view ?? fowAfterLlm;
      assert.equal(view.turn, 2);
      assert.equal(view.active_power, "uk");

      const followUpStep = await invokeCapturedCli([
        "step", "--session", sessionPath, "--end-turn", "--engine-bin", engineBin
      ]);
      assert.equal(followUpStep.exitCode, 0);
      const afterHumanEnd = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
      assert.equal(afterHumanEnd.roleTelemetry.length, afterLlm.roleTelemetry.length);
      assert.deepEqual(afterHumanEnd.staffDispatches, afterLlm.staffDispatches);
    } finally {
      temporary.cleanup();
    }
  });

  /** Verifies step rejects a tampered session file prior to mutation with zero disk writes. */
  test("rejects tampered session prior to step mutation with zero disk writes", async () => {
    const temporary = createTemporaryDirectory("cli-step-tamper");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const sessionPath = path.join(temporary.directoryPath, "tampered.session.json");
      const engineBin = resolveBuiltStdioHostBinary();

      assert.equal(
        (await invokeCapturedCli(["step", "--scenario", scenarioDirectory, "--session", sessionPath, "--end-turn", "--engine-bin", engineBin])).exitCode,
        0
      );
      const tampered = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
      tampered.checkpoints[0].stateHash = "0".repeat(64);
      const tamperedRaw = JSON.stringify(tampered);
      fs.writeFileSync(sessionPath, tamperedRaw, "utf8");

      const rejectedRun = await invokeCapturedCli([
        "step", "--session", sessionPath, "--end-turn", "--engine-bin", engineBin
      ]);
      assert.notEqual(rejectedRun.exitCode, 0);
      assert.equal(fs.readFileSync(sessionPath, "utf8"), tamperedRaw);
    } finally {
      temporary.cleanup();
    }
  });
});
