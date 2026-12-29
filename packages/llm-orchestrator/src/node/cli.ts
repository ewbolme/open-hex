#!/usr/bin/env node
/**
 * Thin command-line entrypoint for `open-hex-cli` using `node:util`
 * `parseArgs({ strict: true })` (`REV-035`) and cooperative `SIGINT`/`SIGTERM`
 * signal handling (`design.md` §2.3.5; covers `G-6`).
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { type CliRuntimeIo, scrubSecrets } from "@open-hex/llm-orchestrator";
import {
  type InspectCommandOptions,
  type ReplayCommandOptions,
  type ResolvedCliIo,
  type RunCommandOptions,
  type ServeCommandOptions,
  type StepCommandOptions,
  executeInspectCommand,
  executeReplayCommand,
  executeRunCommand,
  executeServeCommand,
  executeStepCommand
} from "./cli_commands.js";

const SCRIPT_FILE_PATH = fileURLToPath(import.meta.url);

/** Parsed `parseArgs` values dictionary for one subcommand invocation. */
type ParsedFlagValues = Readonly<Record<string, string | boolean | undefined>>;

/** Typed subcommand handler executing parsed arguments against resolved CLI I/O. */
type ParsedSubcommandAction = (io: ResolvedCliIo) => Promise<number>;

/** Extracts an optional string flag value from `parseArgs` values. */
function stringOption(values: ParsedFlagValues, key: string): string | undefined {
  const optionValue = values[key];
  return typeof optionValue === "string" ? optionValue : undefined;
}

/** Extracts a boolean flag value from `parseArgs` values (default `false`). */
function booleanOption(values: ParsedFlagValues, key: string): boolean {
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

/** Strictly parses `open-hex-cli run` flags and returns its bound execution thunk. */
function parseRunSubcommand(subcommandArgs: readonly string[]): ParsedSubcommandAction {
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
  const options: RunCommandOptions = {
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
  };
  return (io) => executeRunCommand(options, io);
}

/** Strictly parses `open-hex-cli inspect` flags and returns its bound execution thunk. */
function parseInspectSubcommand(subcommandArgs: readonly string[]): ParsedSubcommandAction {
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
  const options: InspectCommandOptions = {
    scenario: stringOption(parsed.values, "scenario"),
    session: stringOption(parsed.values, "session"),
    seed: stringOption(parsed.values, "seed"),
    side: stringOption(parsed.values, "side"),
    engine: stringOption(parsed.values, "engine"),
    engineBin: stringOption(parsed.values, "engine-bin"),
    json: booleanOption(parsed.values, "json")
  };
  return (io) => executeInspectCommand(options, io);
}

/** Strictly parses `open-hex-cli step` flags and returns its bound execution thunk. */
function parseStepSubcommand(subcommandArgs: readonly string[]): ParsedSubcommandAction {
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
  const options: StepCommandOptions = {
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
  };
  return (io) => executeStepCommand(options, io);
}

/** Strictly parses `open-hex-cli replay` flags and returns its bound execution thunk. */
function parseReplaySubcommand(subcommandArgs: readonly string[]): ParsedSubcommandAction {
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
  const options: ReplayCommandOptions = {
    session: stringOption(parsed.values, "session"),
    engine: stringOption(parsed.values, "engine"),
    engineBin: stringOption(parsed.values, "engine-bin"),
    json: booleanOption(parsed.values, "json")
  };
  return (io) => executeReplayCommand(options, io);
}

/** Strictly parses `open-hex-cli serve` flags and returns its bound execution thunk. */
function parseServeSubcommand(subcommandArgs: readonly string[]): ParsedSubcommandAction {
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
  const options: ServeCommandOptions = {
    port: stringOption(parsed.values, "port"),
    webDist: stringOption(parsed.values, "web-dist"),
    scenarioDir: stringOption(parsed.values, "scenario-dir"),
    scenarioArchive: stringOption(parsed.values, "scenario-archive"),
    config: stringOption(parsed.values, "config"),
    callTimeoutMs: stringOption(parsed.values, "call-timeout-ms")
  };
  return (io) => executeServeCommand(options, io);
}

/** Declarative table mapping `open-hex-cli` subcommands to strict flag parsers. */
const SUBCOMMAND_PARSERS: Readonly<
  Record<string, (subcommandArgs: readonly string[]) => ParsedSubcommandAction>
> = {
  run: parseRunSubcommand,
  inspect: parseInspectSubcommand,
  step: parseStepSubcommand,
  replay: parseReplaySubcommand,
  serve: parseServeSubcommand
};

/**
 * Parses `open-hex-cli` subcommand arguments strictly and executes `run`, `inspect`,
 * `step`, `replay`, or `serve`, returning deterministic exit codes (`0`–`4`).
 *
 * Argument syntax errors return Exit Code `2` strictly from `parseArgs`, whereas any
 * unexpected runtime exception during command execution is scrubbed and returns Exit Code `1`.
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
  const parser = Object.hasOwn(SUBCOMMAND_PARSERS, subcommand)
    ? SUBCOMMAND_PARSERS[subcommand]
    : undefined;
  if (parser === undefined) {
    io.stderr(`Unknown subcommand "${subcommand}". Expected run, inspect, step, replay, or serve.`);
    return 2;
  }

  let executeSubcommand: ParsedSubcommandAction;
  try {
    executeSubcommand = parser(argumentsList.slice(1));
  } catch (caughtError) {
    const detail =
      caughtError instanceof Error ? caughtError.message : "Invalid command-line arguments.";
    io.stderr(`Argument error: ${detail}`);
    return 2;
  }

  try {
    return await executeSubcommand(io);
  } catch (caughtError) {
    const detail =
      caughtError instanceof Error ? caughtError.message : "Unexpected CLI runtime failure.";
    io.stderr(`Runtime error: ${scrubSecrets(detail, {})}`);
    return 1;
  }
}

/** Canonicalizes a filesystem path resolving symlinks when present, falling back to `path.resolve`. */
function canonicalizeCliPath(filePath: string): string {
  const resolvedPath = path.resolve(filePath);
  try {
    return fs.realpathSync(resolvedPath);
  } catch {
    return resolvedPath;
  }
}

/** Reports whether this script was executed directly (or through a symlinked bin path) as `open-hex-cli`. */
function isDirectCliInvocation(): boolean {
  const entryArgument = process.argv[1];
  if (typeof entryArgument !== "string" || entryArgument.length === 0) {
    return false;
  }
  const canonicalScriptPath = canonicalizeCliPath(SCRIPT_FILE_PATH);
  const canonicalArgumentPath = canonicalizeCliPath(entryArgument);
  if (process.platform === "win32") {
    return canonicalScriptPath.toLowerCase() === canonicalArgumentPath.toLowerCase();
  }
  return canonicalScriptPath === canonicalArgumentPath;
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
