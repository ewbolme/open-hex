/**
 * Offline integration tests for `open-hex-cli inspect` and `open-hex-cli step`
 * over real `open-hex-stdio-host` (`design.md` §2.3.5; covers `G-6`, `INV-1`).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { describe, test } from "node:test";
import { PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";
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
      assert.equal(parsed.view.viewing_side, "allies");
      assert.equal(parsed.view.active_power, "uk");
      assert.ok(parsed.view.friendly_ground_units.uk_inf_1);
      assert.match(parsed.state_hash, /^[0-9a-f]{64}$/);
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
      assert.deepEqual(parsed.view.friendly_ground_units.uk_inf_1.location.coord, { x: 2, y: 1 });
      assert.match(parsed.state_hash, /^[0-9a-f]{64}$/);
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
      const parsedInspect = JSON.parse(inspectAfterLlm.stdoutText);
      assert.equal(parsedInspect.view.turn, 2);
      assert.equal(parsedInspect.view.active_power, "uk");
      assert.match(parsedInspect.state_hash, /^[0-9a-f]{64}$/);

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
      assert.equal(rejectedRun.exitCode, 1);
      assert.equal(fs.readFileSync(sessionPath, "utf8"), tamperedRaw);
    } finally {
      temporary.cleanup();
    }
  });
});

/** Code Critic regressions: step abort exit codes, completed-match checkpointing, bad action JSON, and fallback prose. */
describe("open-hex-cli step Code Critic regressions (CODE-041, CODE-042, CODE-043, CODE-063)", () => {
  /** Builds a Cut-6-valid Stage 1–2 JSON payload for UK in the minimal land scenario. */
  function buildMinimalUkSeatPayload(bucketHeader) {
    const turn = bucketHeader.turn;
    const roleId = bucketHeader.role_id;
    const archetype = bucketHeader.archetype;
    if (archetype === "intelligence_office") {
      return {
        side_id: "allies",
        major_power_id: "uk",
        role_id: roleId,
        turn,
        strategic_intel_summary: "Holding baseline surveillance.",
        estimated_enemy_spare_resources: "Unknown.",
        inferred_enemy_priorities: ["Hold east"],
        estimated_whereabouts: [],
        sector_assessments: [],
        sector_briefs: [
          {
            theater_command_id: "uk_theater_west",
            threat_summary: "Quiet sector.",
            priority_targets: [],
            suspected_enemy_intent: "Defend."
          }
        ]
      };
    }
    if (archetype === "civilian_leadership") {
      return {
        side_id: "allies",
        major_power_id: "uk",
        role_id: roleId,
        turn,
        strategic_actions: [],
        policy_summary: "Conserve industrial capacity.",
        industrial_outlook: "Steady.",
        strategic_notes: []
      };
    }
    if (archetype === "high_command") {
      return {
        side_id: "allies",
        major_power_id: "uk",
        role_id: roleId,
        turn,
        strategic_actions: [
          {
            domain: "ground",
            action: {
              kind: "reassign_command",
              target: { kind: "ground_unit", id: "uk_inf_1" },
              new_command_node_id: "uk_theater_west"
            }
          }
        ],
        standing_directives: {
          national_intent: "Hold western flank.",
          theater_directives: [
            {
              theater_command_id: "uk_theater_west",
              posture_guidance: "defensive",
              priority: 5,
              objectives_summary: "Hold positions.",
              constraints: []
            }
          ]
        },
        strategic_notes: []
      };
    }
    return {
      side_id: "allies",
      major_power_id: "uk",
      theater_command_id: "uk_theater_west",
      role_id: roleId,
      turn,
      sector_status: "holding",
      frontline_assessment: "Forward line steady.",
      logistics_and_supply_summary: "Supply intact.",
      enemy_activity_summary: "No hostile attack.",
      recommended_priorities: ["Hold line"],
      resource_requests: []
    };
  }

  /** CODE-041: Verifies pre-aborted io.signal rejects step with Exit Code 1 and zero session writes. */
  test("returns Exit Code 1 without mutating disk when step receives a pre-aborted signal", async () => {
    const temporary = createTemporaryDirectory("cli-step-code041-pre");
    try {
      const engineBin = resolveBuiltStdioHostBinary();
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const preAbortedSessionPath = path.join(temporary.directoryPath, "pre_aborted.session.json");
      const preAbortController = new AbortController();
      preAbortController.abort();

      const preAbortedRun = await invokeCapturedCli(
        [
          "step", "--scenario", scenarioDirectory, "--session", preAbortedSessionPath,
          "--end-turn", "--engine-bin", engineBin
        ],
        { signal: preAbortController.signal }
      );
      assert.equal(preAbortedRun.exitCode, 1);
      assert.equal(fs.existsSync(preAbortedSessionPath), false);

      const neighborSessionPath = path.join(temporary.directoryPath, "neighbor.session.json");
      const neighborRun = await invokeCapturedCli(
        [
          "step", "--scenario", scenarioDirectory, "--session", neighborSessionPath,
          "--end-turn", "--engine-bin", engineBin
        ],
        { signal: new AbortController().signal }
      );
      assert.equal(neighborRun.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });

  /** Starts a local mock provider HTTP server that aborts `abortController` on Stage 3 operational dispatch. */
  async function startCase3AbortServer(abortController) {
    const server = http.createServer((request, response) => {
      const chunks = [];
      request.on("data", (chunk) => chunks.push(chunk));
      request.on("end", () => {
        const parsedBody = JSON.parse(Buffer.concat(chunks).toString("utf8"));
        const bucketHeader = JSON.parse(parsedBody.messages[1].content.split("\n")[1]).header;
        if (bucketHeader.phase === "operational") {
          abortController.abort();
          response.writeHead(500, { "content-type": "application/json", connection: "close" });
          response.end(JSON.stringify({ error: "aborted during operational stage" }));
          return;
        }
        const payload = buildMinimalUkSeatPayload(bucketHeader);
        response.writeHead(200, { "content-type": "application/json", connection: "close" });
        response.end(
          JSON.stringify({
            model: parsedBody.model,
            choices: [{ finish_reason: "stop", message: { content: JSON.stringify(payload) } }],
            usage: { prompt_tokens: 100, completion_tokens: 40 }
          })
        );
      });
    });
    await new Promise((resolve, reject) => {
      server.once("error", reject);
      server.listen(0, "127.0.0.1", () => {
        server.off("error", reject);
        resolve();
      });
    });
    const address = server.address();
    assert.ok(address && typeof address === "object");
    return { server, port: address.port };
  }

  /** CODE-041: Verifies Case 3 post-mutation aborted step --run-llm-turn persists atomically and exits 1. */
  test("persists session atomically and returns Exit Code 1 on Case 3 mid-turn aborted step --run-llm-turn", async () => {
    const temporary = createTemporaryDirectory("cli-step-code041-case3");
    let case3Server = null;
    try {
      const engineBin = resolveBuiltStdioHostBinary();
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const case3AbortController = new AbortController();
      const started = await startCase3AbortServer(case3AbortController);
      case3Server = started.server;

      const configPath = path.join(temporary.directoryPath, "case3.config.json");
      const case3SessionPath = path.join(temporary.directoryPath, "case3.session.json");
      fs.writeFileSync(
        configPath,
        JSON.stringify({
          config_version: "1.0",
          providers: {
            local_mock: {
              providerId: "local_mock",
              kind: "openai_compatible",
              baseUrl: `http://127.0.0.1:${started.port}/v1`,
              defaultModel: "mock-model"
            }
          },
          powerProviderMap: { uk: "local_mock", germany: "local_mock" },
          limits: { maxTransportRetries: 0, maxSemanticRetries: 0 }
        })
      );

      const case3Run = await invokeCapturedCli(
        [
          "step", "--scenario", scenarioDirectory, "--session", case3SessionPath,
          "--run-llm-turn", "--mode", "llm", "--config", configPath, "--engine-bin", engineBin
        ],
        { signal: case3AbortController.signal }
      );
      assert.equal(case3AbortController.signal.aborted, true);
      assert.equal(case3Run.exitCode, 1);
      assert.equal(fs.existsSync(case3SessionPath), true);

      const savedCase3Session = JSON.parse(fs.readFileSync(case3SessionPath, "utf8"));
      assert.equal(savedCase3Session.hasUncommittedHumanActions, false);
      assert.ok(savedCase3Session.replayStream.length >= 2);
      assert.equal(
        savedCase3Session.replayStream.some(
          (entry) => entry.kind === "action" && entry.action?.action?.kind === "reassign_command"
        ),
        true
      );
      assert.equal(savedCase3Session.replayStream.at(-1)?.kind, "end_turn");
      assert.equal(savedCase3Session.checkpoints.length, 1);

      const stage3Record = savedCase3Session.roleTelemetry.find(
        (record) => record.correlation.stage_id === "stage_ops" && record.correlation.role_id === "theater_west"
      );
      assert.ok(stage3Record, "Expected Stage 3 operational telemetry record");
      assert.equal(stage3Record.status, "fallback");
      assert.equal(stage3Record.fallbackCause, "aborted");
      for (const [stageId, roleId] of [
        ["stage_report", "theater_west"],
        ["stage_strat_intel", "intel"],
        ["stage_strat_intel", "civilian"],
        ["stage_strat_hc", "high_cmd"]
      ]) {
        const seatRecord = savedCase3Session.roleTelemetry.find(
          (record) => record.correlation.stage_id === stageId && record.correlation.role_id === roleId
        );
        assert.ok(seatRecord, `Expected telemetry record for ${stageId}:${roleId}`);
        assert.equal(seatRecord.status, "succeeded", `${stageId}:${roleId}`);
      }

      const replayRun = await invokeCapturedCli([
        "replay", "--session", case3SessionPath, "--engine-bin", engineBin
      ]);
      assert.equal(replayRun.exitCode, 0);

      const unabortedMockSessionPath = path.join(temporary.directoryPath, "unaborted_mock.session.json");
      const unabortedMockRun = await invokeCapturedCli(
        [
          "step", "--scenario", scenarioDirectory, "--session", unabortedMockSessionPath,
          "--run-llm-turn", "--mode", "mock", "--engine-bin", engineBin
        ],
        { signal: new AbortController().signal }
      );
      assert.equal(unabortedMockRun.exitCode, 0);
      assert.equal(fs.existsSync(unabortedMockSessionPath), true);
    } finally {
      if (case3Server && case3Server.listening) {
        case3Server.closeAllConnections();
        await new Promise((resolve) => case3Server.close(resolve));
      }
      temporary.cleanup();
    }
  });

  /** Writes a CommonJS preload fake stdio host that declares victory after the first end_turn. */
  function writeVictorStdioHostScript(directoryPath) {
    const victorHostPath = path.join(directoryPath, "victor_stdio_host.cjs");
    const initialHash = "a".repeat(64);
    const victoryHash = "b".repeat(64);
    const bundleHash = "c".repeat(64);
    const minimalTopology = {
      staff_cycle: [
        { stage_id: "stage_report", phase: "report", roles: ["theater_branch_commander"] },
        { stage_id: "stage_ops", phase: "operational", roles: ["theater_branch_commander"] }
      ],
      major_powers: {
        uk: {
          side_id: "allies",
          national_high_command: "uk_nhc",
          command_tree: {
            uk_nhc: { kind: "national_high_command", parent: null, children: ["uk_theater_west"] },
            uk_theater_west: { kind: "theater_branch_command", parent: "uk_nhc", children: [] }
          },
          roles: {
            theater_west: { archetype: "theater_branch_commander", command_node_id: "uk_theater_west" }
          }
        }
      }
    };
    const hostSource = [
      `const { EventEmitter } = require("node:events");`,
      `const realStdin = process.stdin;`,
      `Object.defineProperty(process, "stdin", { value: Object.assign(new EventEmitter(), { setEncoding() {}, resume() {}, pause() {}, isTTY: false }), configurable: true });`,
      `const expectedAbi = ${JSON.stringify(PROTOCOL_ABI_VERSION)};`,
      `const topology = ${JSON.stringify(minimalTopology)};`,
      `let victor = null;`,
      `let stateHash = ${JSON.stringify(initialHash)};`,
      `const makeSummary = () => ({`,
      `  turn: 1, active_side: "allies", active_side_id: "allies", active_power: "uk",`,
      `  victor, stage: "turn_start", scenario_bundle_hash: ${JSON.stringify(bundleHash)},`,
      `  state_hash: stateHash, role_topology: topology`,
      `});`,
      `let buffer = "";`,
      `realStdin.setEncoding("utf8");`,
      `realStdin.on("data", (chunk) => {`,
      `  buffer += chunk;`,
      `  while (buffer.includes("\\n")) {`,
      `    const newlineIndex = buffer.indexOf("\\n");`,
      `    const line = buffer.slice(0, newlineIndex);`,
      `    buffer = buffer.slice(newlineIndex + 1);`,
      `    if (!line.trim()) continue;`,
      `    const parsedRequest = JSON.parse(line);`,
      `    if (parsedRequest.op === "shutdown") {`,
      `      process.stdout.write(JSON.stringify({ kind: "shutdown_ack" }) + "\\n", () => process.exit(0));`,
      `      return;`,
      `    }`,
      `    if (parsedRequest.op === "abi_version") {`,
      `      process.stdout.write(JSON.stringify({ kind: "abi_version", abi_version: expectedAbi }) + "\\n");`,
      `    } else if (parsedRequest.op === "init_match") {`,
      `      victor = null; stateHash = ${JSON.stringify(initialHash)};`,
      `      process.stdout.write(JSON.stringify({ kind: "state_summary", summary: makeSummary() }) + "\\n");`,
      `    } else if (parsedRequest.op === "end_turn") {`,
      `      victor = "allies"; stateHash = ${JSON.stringify(victoryHash)};`,
      `      process.stdout.write(JSON.stringify({`,
      `        kind: "turn_ended", result: {`,
      `          completed_turn: 1, completed_power: "uk", completed_side_id: "allies",`,
      `          transient_reveals_cleared: true,`,
      `          turn_event_log: { viewing_side: "allies", turn: 1, truncated_count: 0, entries: [] },`,
      `          combat_reports: { viewing_side: "allies", turn: 1, truncated_count: 0, reports: [] },`,
      `          next_turn: 1, next_active_side: "allies", next_active_power: "uk", state_hash: stateHash`,
      `        }`,
      `      }) + "\\n");`,
      `    } else {`,
      `      process.stdout.write(JSON.stringify({ kind: "state_summary", summary: makeSummary() }) + "\\n");`,
      `    }`,
      `  }`,
      `});`,
      `realStdin.on("end", () => process.exit(0));`
    ].join("\n");
    fs.writeFileSync(victorHostPath, hostSource, "utf8");
    return victorHostPath;
  }

  /** CODE-042: Verifies step --run-llm-turn on a completed match (victor !== null) avoids duplicate checkpoint indexes. */
  test("succeeds without pushing a duplicate checkpoint index when running step --run-llm-turn on a completed match", async () => {
    const temporary = createTemporaryDirectory("cli-step-code042");
    const previousNodeOptions = process.env.NODE_OPTIONS;
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const victorHostPath = writeVictorStdioHostScript(temporary.directoryPath);
      const completedSessionPath = path.join(temporary.directoryPath, "completed.session.json");
      const requireFlag = `--require ${JSON.stringify(victorHostPath.replace(/\\/g, "/"))}`;
      process.env.NODE_OPTIONS = previousNodeOptions ? `${previousNodeOptions} ${requireFlag}` : requireFlag;

      const seedVictoryTurn = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", completedSessionPath,
        "--end-turn", "--engine-bin", process.execPath
      ]);
      assert.equal(seedVictoryTurn.exitCode, 0, `seedVictoryTurn stderr: ${seedVictoryTurn.stderrText}`);

      const postVictoryStep = await invokeCapturedCli([
        "step", "--session", completedSessionPath, "--run-llm-turn", "--mode", "fallback",
        "--engine-bin", process.execPath
      ]);
      assert.equal(postVictoryStep.exitCode, 0, `postVictoryStep stderr: ${postVictoryStep.stderrText}`);
      const savedCompleted = JSON.parse(fs.readFileSync(completedSessionPath, "utf8"));
      assert.equal(savedCompleted.checkpoints.length, 1);

      if (previousNodeOptions === undefined) {
        delete process.env.NODE_OPTIONS;
      } else {
        process.env.NODE_OPTIONS = previousNodeOptions;
      }

      const activeSessionPath = path.join(temporary.directoryPath, "active.session.json");
      const realEngineBin = resolveBuiltStdioHostBinary();
      assert.equal(
        (
          await invokeCapturedCli([
            "step", "--scenario", scenarioDirectory, "--session", activeSessionPath,
            "--end-turn", "--engine-bin", realEngineBin
          ])
        ).exitCode,
        0
      );
      const activeAdvance = await invokeCapturedCli([
        "step", "--session", activeSessionPath, "--run-llm-turn", "--mode", "fallback",
        "--engine-bin", realEngineBin
      ]);
      assert.equal(activeAdvance.exitCode, 0);
      assert.equal(JSON.parse(fs.readFileSync(activeSessionPath, "utf8")).checkpoints.length, 2);
    } finally {
      if (previousNodeOptions === undefined) {
        delete process.env.NODE_OPTIONS;
      } else {
        process.env.NODE_OPTIONS = previousNodeOptions;
      }
      temporary.cleanup();
    }
  });

  /** CODE-043: Verifies malformed --action-json schema exits 2 instead of Exit 1 engine error. */
  test("exits 2 on malformed --action-json schema while accepting valid TurnAction JSON", async () => {
    const temporary = createTemporaryDirectory("cli-step-code043");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const engineBin = resolveBuiltStdioHostBinary();
      const badSessionPath = path.join(temporary.directoryPath, "bad_action.session.json");

      const malformedActionRun = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", badSessionPath,
        "--action-json", '{"bad":true}', "--engine-bin", engineBin
      ]);
      assert.equal(malformedActionRun.exitCode, 2);
      assert.equal(fs.existsSync(badSessionPath), false);

      const goodSessionPath = path.join(temporary.directoryPath, "good_action.session.json");
      const legalActionRun = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", goodSessionPath,
        "--action-json", JSON.stringify(LEGAL_UK_GROUND_MOVE_ACTION), "--engine-bin", engineBin
      ]);
      assert.equal(legalActionRun.exitCode, 0);
    } finally {
      temporary.cleanup();
    }
  });

  /** CODE-063: Verifies default fallback mode step --run-llm-turn reports fallback mode without claiming LLM completion. */
  test("reports fallback mode accurately on default step --run-llm-turn instead of printing Completed LLM turn", async () => {
    const temporary = createTemporaryDirectory("cli-step-code063");
    try {
      const scenarioDirectory = writeMinimalLandScenarioDirectory(path.join(temporary.directoryPath, "scenario"));
      const engineBin = resolveBuiltStdioHostBinary();
      const fallbackSessionPath = path.join(temporary.directoryPath, "fallback_step.session.json");

      const fallbackStepRun = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", fallbackSessionPath,
        "--run-llm-turn", "--engine-bin", engineBin
      ]);
      assert.equal(fallbackStepRun.exitCode, 0);
      assert.equal(fallbackStepRun.stdoutText.includes("Completed LLM turn"), false, fallbackStepRun.stdoutText);
      assert.equal(fallbackStepRun.stdoutText.toLowerCase().includes("fallback"), true, fallbackStepRun.stdoutText);

      const mockSessionPath = path.join(temporary.directoryPath, "mock_step.session.json");
      const mockStepRun = await invokeCapturedCli([
        "step", "--scenario", scenarioDirectory, "--session", mockSessionPath,
        "--run-llm-turn", "--mode", "mock", "--engine-bin", engineBin
      ]);
      assert.equal(mockStepRun.exitCode, 0);
      assert.equal(mockStepRun.stdoutText.includes("state_hash="), true);
    } finally {
      temporary.cleanup();
    }
  });
});
