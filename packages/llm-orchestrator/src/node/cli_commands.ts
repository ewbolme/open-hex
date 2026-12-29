/**
 * Re-export barrel preserving `open-hex-cli` command handler and exit-code
 * imports across split single-job CLI modules (`design.md` §2.3.5).
 */

export { type ResolvedCliIo, mapErrorCodeToExitCode } from "./cli_formatters.js";
export {
  type InspectCommandOptions,
  type ReplayCommandOptions,
  executeInspectCommand,
  executeReplayCommand
} from "./cli_inspect_replay.js";
export { type RunCommandOptions, executeRunCommand } from "./cli_run.js";
export { DEFAULT_CLI_MATCH_SEED } from "./cli_runtime.js";
export { type ServeCommandOptions, executeServeCommand } from "./cli_serve.js";
export { type StepCommandOptions, executeStepCommand } from "./cli_step.js";
