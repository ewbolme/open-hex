/**
 * Node-only public entrypoint for `@open-hex/llm-orchestrator/node` (`design.md` §2.2.4).
 *
 * Exports `resolveStdioHostBinary`, `createStdioEngineTransport`,
 * `createNodeFsStorageAdapter`, `packScenarioDirToOpenHexBytes`,
 * `startLocalLauncherServer`, and programmatic `runCli`.
 */

export { runCli } from "./cli.js";
export { createNodeFsStorageAdapter } from "./fs_storage.js";
export { startLocalLauncherServer } from "./launcher_server.js";
export { packScenarioDirToOpenHexBytes } from "./scenario_zip_packer.js";
export { createStdioEngineTransport, resolveStdioHostBinary } from "./stdio_transport.js";
