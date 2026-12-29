/**
 * Workspace-root path resolution anchored strictly to `import.meta.url`
 * rather than `process.cwd()` (`design.md` §2.2.3).
 */

import path from "node:path";
import { fileURLToPath } from "node:url";

const MODULE_DIRECTORY = path.dirname(fileURLToPath(import.meta.url));

/**
 * Resolves the Open-Hex monorepo workspace root relative to this compiled module's
 * location (`packages/llm-orchestrator/dist/node` -> 4 levels up).
 *
 * @returns Absolute filesystem path to the repository workspace root.
 */
export function resolveWorkspaceRoot(): string {
  return path.resolve(MODULE_DIRECTORY, "..", "..", "..", "..");
}

/**
 * Resolves the default static UI bundle directory (`packages/web-client/dist`)
 * relative to the workspace root.
 *
 * @returns Absolute path to the default web client distribution directory.
 */
export function resolveDefaultWebDistDirectory(): string {
  return path.join(resolveWorkspaceRoot(), "packages", "web-client", "dist");
}

/**
 * Resolves the default unpacked scenario pack directory (`scenarios/europe_atlantic`)
 * relative to the workspace root.
 *
 * @returns Absolute path to the default scenario directory.
 */
export function resolveDefaultScenarioDirectory(): string {
  return path.join(resolveWorkspaceRoot(), "scenarios", "europe_atlantic");
}
