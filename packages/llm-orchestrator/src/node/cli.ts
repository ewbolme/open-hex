#!/usr/bin/env node
/**
 * Thin command-line entrypoint for `open-hex-cli` using `node:util`
 * `parseArgs({ strict: true })` (`REV-035`) and cooperative `SIGINT`/`SIGTERM`
 * signal handling (`design.md` §2.3.5; covers `G-6`).
 */

import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import type { CliRuntimeIo } from "@open-hex/llm-orchestrator";
import {
  type ResolvedCliIo,
  executeInspectCommand,
  executeReplayCommand,
  executeRunCommand,
  executeServeCommand,
  executeStepCommand
} from "./cli_commands.js";

const SCRIPT_FILE_PATH = fileURLToPath(import.meta.url);

/** Extracts an optional string flag value from `parseArgs` values. */
function stringOption(
  values: Readonly<Record<string, string | boolean | undefined>>,
  key: string
): string | undefined {
  const value = values[key];
  return typeof value === "string" ? value : undefined;
}

/** Extracts a boolean flag value from `parseArgs` values (default `false`). */
function booleanOption(
  values: Readonly<Record<string, string | boolean | undefined>>,
  key: string
): boolean {
  return values[key] === true;
}

/** Resolves injectable `CliRuntimeIo` hooks with Node stdout/stderr/env/cwd defaults. */
function resolveRuntimeIo(io?: CliRuntimeIo): ResolvedCliIo {
  return {
    stdout: io?.stdout ?? ((line: string) => process.stdout.write(`${line}\n`)),
    stderr: io?.stderr ?? ((line: string) => process.stderr.write(`${line}\n`)),
    env: io?.env ?? process.env,
    cwd: io?.cwd ?? process.cwd(),
    signal: io?.signal
  };
}

/**
 * Parses `open-hex-cli` subcommand arguments strictly and executes `run`, `inspect`,
 * `step`, `replay`, or `serve`, returning deterministic exit codes (`0`–`4`).
 *
 * @param argumentsList - CLI arguments excluding `node` and script path.
 * @param runtimeIo - Optional stdout, stderr, env, cwd, and AbortSignal overrides.
 * @returns Deterministic process exit code (`0`–`4`).
 */
export async function runCli(
  argumentsList: readonly string[],
  runtimeIo?: CliRuntimeIo
): Promise<number> {
  const io = resolveRuntimeIo(runtimeIo);
  if (argumentsList.length === 0) {
    io.stderr("Usage: open-hex-cli <run|inspect|step|replay|serve> [flags]");
    return 2;
  }

  const subcommand = argumentsList[0]!;
  const subcommandArgs = argumentsList.slice(1);

  try {
    if (subcommand === "run") {
      const parsed = parseArgs({
        args: subcommandArgs,
        strict: true,
        allowPositionals: false,
        options: {
          scenario: { type: "string" },
          seed: { type: "string" },
          turns: { type: "string" },
          mode: { type: "string" },
          config: { type: "string" },
          session: { type: "string" },
          "log-jsonl": { type: "string" },
          "replay-verify": { type: "boolean" },
          "max-fallback-rate": { type: "string" },
          engine: { type: "string" },
          "engine-bin": { type: "string" },
          json: { type: "boolean" }
        }
      });
      return await executeRunCommand(
        {
          scenario: stringOption(parsed.values, "scenario"),
          seed: stringOption(parsed.values, "seed"),
          turns: stringOption(parsed.values, "turns"),
          mode: stringOption(parsed.values, "mode"),
          config: stringOption(parsed.values, "config"),
          session: stringOption(parsed.values, "session"),
          logJsonl: stringOption(parsed.values, "log-jsonl"),
          replayVerify: booleanOption(parsed.values, "replay-verify"),
          maxFallbackRate: stringOption(parsed.values, "max-fallback-rate"),
          engine: stringOption(parsed.values, "engine"),
          engineBin: stringOption(parsed.values, "engine-bin"),
          json: booleanOption(parsed.values, "json")
        },
        io
      );
    }

    if (subcommand === "inspect") {
      const parsed = parseArgs({
        args: subcommandArgs,
        strict: true,
        allowPositionals: false,
        options: {
          scenario: { type: "string" },
          session: { type: "string" },
          seed: { type: "string" },
          side: { type: "string" },
          engine: { type: "string" },
          "engine-bin": { type: "string" },
          json: { type: "boolean" }
        }
      });
      return await executeInspectCommand(
        {
          scenario: stringOption(parsed.values, "scenario"),
          session: stringOption(parsed.values, "session"),
          seed: stringOption(parsed.values, "seed"),
          side: stringOption(parsed.values, "side"),
          engine: stringOption(parsed.values, "engine"),
          engineBin: stringOption(parsed.values, "engine-bin"),
          json: booleanOption(parsed.values, "json")
        },
        io
      );
    }

    if (subcommand === "step") {
      const parsed = parseArgs({
        args: subcommandArgs,
        strict: true,
        allowPositionals: false,
        options: {
          session: { type: "string" },
          scenario: { type: "string" },
          seed: { type: "string" },
          "action-json": { type: "string" },
          "action-file": { type: "string" },
          "run-llm-turn": { type: "boolean" },
          mode: { type: "string" },
          config: { type: "string" },
          "end-turn": { type: "boolean" },
          engine: { type: "string" },
          "engine-bin": { type: "string" },
          json: { type: "boolean" }
        }
      });
      return await executeStepCommand(
        {
          session: stringOption(parsed.values, "session"),
          scenario: stringOption(parsed.values, "scenario"),
          seed: stringOption(parsed.values, "seed"),
          actionJson: stringOption(parsed.values, "action-json"),
          actionFile: stringOption(parsed.values, "action-file"),
          runLlmTurn: booleanOption(parsed.values, "run-llm-turn"),
          mode: stringOption(parsed.values, "mode"),
          config: stringOption(parsed.values, "config"),
          endTurn: booleanOption(parsed.values, "end-turn"),
          engine: stringOption(parsed.values, "engine"),
          engineBin: stringOption(parsed.values, "engine-bin"),
          json: booleanOption(parsed.values, "json")
        },
        io
      );
    }

    if (subcommand === "replay") {
      const parsed = parseArgs({
        args: subcommandArgs,
        strict: true,
        allowPositionals: false,
        options: {
          session: { type: "string" },
          engine: { type: "string" },
          "engine-bin": { type: "string" },
          json: { type: "boolean" }
        }
      });
      return await executeReplayCommand(
        {
          session: stringOption(parsed.values, "session"),
          engine: stringOption(parsed.values, "engine"),
          engineBin: stringOption(parsed.values, "engine-bin"),
          json: booleanOption(parsed.values, "json")
        },
        io
      );
    }

    if (subcommand === "serve") {
      const parsed = parseArgs({
        args: subcommandArgs,
        strict: true,
        allowPositionals: false,
        options: {
          port: { type: "string" },
          "web-dist": { type: "string" },
          "scenario-dir": { type: "string" },
          "scenario-archive": { type: "string" },
          config: { type: "string" },
          "call-timeout-ms": { type: "string" }
        }
      });
      return await executeServeCommand(
        {
          port: stringOption(parsed.values, "port"),
          webDist: stringOption(parsed.values, "web-dist"),
          scenarioDir: stringOption(parsed.values, "scenario-dir"),
          scenarioArchive: stringOption(parsed.values, "scenario-archive"),
          config: stringOption(parsed.values, "config"),
          callTimeoutMs: stringOption(parsed.values, "call-timeout-ms")
        },
        io
      );
    }

    io.stderr(`Unknown subcommand "${subcommand}". Expected run, inspect, step, replay, or serve.`);
    return 2;
  } catch (caughtError) {
    const detail =
      caughtError instanceof Error ? caughtError.message : "Invalid command-line arguments.";
    io.stderr(`Argument error: ${detail}`);
    return 2;
  }
}

/** Reports whether this script was executed directly as the `open-hex-cli` binary. */
function isDirectCliInvocation(): boolean {
  const entryArgument = process.argv[1];
  if (typeof entryArgument !== "string" || entryArgument.length === 0) {
    return false;
  }
  const resolvedArgument = path.resolve(entryArgument);
  if (process.platform === "win32") {
    return SCRIPT_FILE_PATH.toLowerCase() === resolvedArgument.toLowerCase();
  }
  return SCRIPT_FILE_PATH === resolvedArgument;
}

if (isDirectCliInvocation()) {
  const abortController = new AbortController();
  let signalCount = 0;
  const handleSignal = (): void => {
    signalCount += 1;
    if (signalCount === 1) {
      abortController.abort();
      return;
    }
    process.exit(1);
  };
  process.on("SIGINT", handleSignal);
  process.on("SIGTERM", handleSignal);

  void runCli(process.argv.slice(2), { signal: abortController.signal }).then((exitCode) => {
    process.off("SIGINT", handleSignal);
    process.off("SIGTERM", handleSignal);
    process.exitCode = exitCode;
  });
}
