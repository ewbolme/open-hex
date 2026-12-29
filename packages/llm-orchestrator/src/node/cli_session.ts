/**
 * Fail-closed `CliSessionFile` schema validation, atomic persistence via
 * `NodeFsStorageAdapter`, and deterministic Turn-0 action-only replay parity
 * verification (`design.md` §2.2.4, §2.3.5; covers `G-6`, `INV-2`).
 */

import fs from "node:fs";
import path from "node:path";
import type { EngineStateSummary, ScenarioLoadSource } from "@open-hex/protocol-types";
import {
  CREDENTIAL_CONFIG_KEYS,
  type CliReplayStreamEntry,
  type CliSessionCheckpoint,
  type CliSessionFile,
  type EngineTransport,
  type OrchestratorResult,
  PROTOCOL_ABI_VERSION
} from "@open-hex/llm-orchestrator";
import {
  errorResult,
  findUnknownObjectKey,
  isPlainObject,
  isSafeIntegerInRange,
  isValidDigestHex,
  isValidMatchSeedHex,
  okResult,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";
import { createNodeFsStorageAdapter } from "./fs_storage.js";

/** Allowed top-level keys on `CliSessionFile`. */
const SESSION_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "session_version",
  "protocol_abi_version",
  "scenario_bundle_hash",
  "scenarioSource",
  "matchSeed",
  "hasUncommittedHumanActions",
  "replayStream",
  "initialStateHash",
  "checkpoints",
  "sealedMemories",
  "staffDispatches",
  "roleTelemetry"
]);

/** Set of credential/endpoint keys forbidden anywhere inside `CliSessionFile`. */
const FORBIDDEN_CREDENTIAL_KEY_SET: ReadonlySet<string> = new Set(CREDENTIAL_CONFIG_KEYS);

/** Detailed replay parity report returned by `replaySessionOnTransport`. */
export interface ReplayVerificationReport {
  readonly verifiedCheckpoints: number;
  readonly finalSummary: EngineStateSummary;
}

/** Recursively scans a parsed JSON value for any forbidden `CREDENTIAL_CONFIG_KEYS` property. */
function findForbiddenCredentialKeyDeep(candidate: unknown, depth = 0): string | null {
  if (depth > 32) {
    return null;
  }
  if (Array.isArray(candidate)) {
    for (const item of candidate) {
      const found = findForbiddenCredentialKeyDeep(item, depth + 1);
      if (found !== null) {
        return found;
      }
    }
    return null;
  }
  if (isPlainObject(candidate)) {
    for (const [key, entryValue] of Object.entries(candidate)) {
      if (FORBIDDEN_CREDENTIAL_KEY_SET.has(key)) {
        return key;
      }
      const nested = findForbiddenCredentialKeyDeep(entryValue, depth + 1);
      if (nested !== null) {
        return nested;
      }
    }
  }
  return null;
}

/** Validates `CliSessionFile.scenarioSource` against Cut 5 `ScenarioLoadSource`. */
function isValidScenarioSource(candidate: unknown): candidate is ScenarioLoadSource {
  if (!isPlainObject(candidate)) {
    return false;
  }
  if (candidate.kind === "directory_path") {
    return typeof candidate.path === "string" && candidate.path.trim().length > 0;
  }
  if (candidate.kind === "open_hex_archive_base64") {
    return typeof candidate.openhex_base64 === "string" && candidate.openhex_base64.length > 0;
  }
  return false;
}

/** Validates `CliSessionFile.replayStream` entries fail-closed. */
function validateReplayStream(candidate: unknown): OrchestratorResult<readonly CliReplayStreamEntry[]> {
  if (!Array.isArray(candidate)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session replayStream must be an array.",
      false
    );
  }
  for (let i = 0; i < candidate.length; i += 1) {
    const entry = candidate[i];
    if (!isPlainObject(entry)) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session replayStream[${i}] must be an object.`,
        false
      );
    }
    if (entry.kind === "end_turn") {
      if (Object.keys(entry).length !== 1) {
        return errorResult(
          "SESSION_INTEGRITY_ERROR",
          `Session replayStream[${i}] end_turn entry contains unexpected keys.`,
          false
        );
      }
      continue;
    }
    if (entry.kind === "action") {
      if (Object.keys(entry).length !== 2 || !isPlainObject(entry.action)) {
        return errorResult(
          "SESSION_INTEGRITY_ERROR",
          `Session replayStream[${i}] action entry must contain only kind and action object.`,
          false
        );
      }
      continue;
    }
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session replayStream[${i}] has unsupported entry kind.`,
      false
    );
  }
  return okResult(candidate as readonly CliReplayStreamEntry[]);
}

/** Validates strictly increasing `checkpoints` bounds matching `replayStreamLength`. */
function validateSessionCheckpoints(
  candidate: unknown,
  replayStreamLength: number
): OrchestratorResult<readonly CliSessionCheckpoint[]> {
  if (!Array.isArray(candidate)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session checkpoints must be an array.",
      false
    );
  }
  let previousIndex = -1;
  for (let i = 0; i < candidate.length; i += 1) {
    const checkpoint = candidate[i];
    if (!isPlainObject(checkpoint) || Object.keys(checkpoint).length !== 2) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session checkpoint[${i}] must contain strictly afterStreamIndex and stateHash.`,
        false
      );
    }
    if (
      !isSafeIntegerInRange(checkpoint.afterStreamIndex, 0, Math.max(0, replayStreamLength - 1)) ||
      replayStreamLength === 0
    ) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session checkpoint[${i}].afterStreamIndex is out of replayStream bounds.`,
        false
      );
    }
    if (checkpoint.afterStreamIndex <= previousIndex) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        "Session checkpoints must have strictly increasing afterStreamIndex values.",
        false
      );
    }
    if (!isValidDigestHex(checkpoint.stateHash)) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session checkpoint[${i}].stateHash must be a 64-character lowercase hex digest.`,
        false
      );
    }
    previousIndex = checkpoint.afterStreamIndex;
  }

  if (replayStreamLength > 0) {
    if (candidate.length === 0 || previousIndex !== replayStreamLength - 1) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        "Non-empty session replayStream must end with a checkpoint at replayStream.length - 1.",
        false
      );
    }
  }

  return okResult(candidate as readonly CliSessionCheckpoint[]);
}

/**
 * Validates a parsed `CliSessionFile` fail-closed against `session_version: "1.0"`,
 * `PROTOCOL_ABI_VERSION`, forbidden credential keys, unknown keys, and checkpoint bounds.
 *
 * @param candidate - Parsed untrusted session JSON payload.
 * @param sessionLabel - Session path label used in operator-facing error messages.
 * @returns Validated `CliSessionFile` on success, or `SESSION_INTEGRITY_ERROR`.
 */
export function validateCliSessionFile(
  candidate: unknown,
  sessionLabel: string
): OrchestratorResult<CliSessionFile> {
  if (!isPlainObject(candidate)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session file "${sessionLabel}" must contain a plain JSON object.`,
      false
    );
  }
  const forbiddenCredentialKey = findForbiddenCredentialKeyDeep(candidate);
  if (forbiddenCredentialKey !== null) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Forbidden credential key "${forbiddenCredentialKey}" in ${sessionLabel} — remove provider fields from session files and supply credentials only via runtime --config.`,
      false
    );
  }
  const unknownTopKey = findUnknownObjectKey(candidate, SESSION_ALLOWED_KEYS);
  if (unknownTopKey !== null) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Unknown key "${unknownTopKey}" in session file "${sessionLabel}".`,
      false
    );
  }
  if (candidate.session_version !== "1.0") {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Unsupported session_version "${String(candidate.session_version)}" in "${sessionLabel}"; expected "1.0".`,
      false
    );
  }
  if (candidate.protocol_abi_version !== PROTOCOL_ABI_VERSION) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session protocol_abi_version does not match expected "${PROTOCOL_ABI_VERSION}".`,
      false
    );
  }
  if (!isValidDigestHex(candidate.scenario_bundle_hash)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session scenario_bundle_hash must be a 64-character lowercase hex digest.",
      false
    );
  }
  if (!isValidScenarioSource(candidate.scenarioSource)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session scenarioSource must be a valid directory_path or open_hex_archive_base64 source.",
      false
    );
  }
  if (!isValidMatchSeedHex(candidate.matchSeed)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session matchSeed must be a 16-character lowercase hex string.",
      false
    );
  }
  if (typeof candidate.hasUncommittedHumanActions !== "boolean") {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session hasUncommittedHumanActions must be a boolean.",
      false
    );
  }
  if (!isValidDigestHex(candidate.initialStateHash)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session initialStateHash must be a 64-character lowercase hex digest.",
      false
    );
  }
  if (!isPlainObject(candidate.sealedMemories)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session sealedMemories must be a plain object.",
      false
    );
  }
  if (!Array.isArray(candidate.staffDispatches) || !Array.isArray(candidate.roleTelemetry)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session staffDispatches and roleTelemetry must be arrays.",
      false
    );
  }

  const streamCheck = validateReplayStream(candidate.replayStream);
  if (!streamCheck.ok) {
    return streamCheck;
  }
  const checkpointsCheck = validateSessionCheckpoints(
    candidate.checkpoints,
    streamCheck.value.length
  );
  if (!checkpointsCheck.ok) {
    return checkpointsCheck;
  }

  return okResult(candidate as unknown as CliSessionFile);
}

/** Reads and validates a `CliSessionFile` from disk without reflecting malformed JSON excerpts. */
export function readAndValidateCliSessionFile(
  sessionPath: string
): OrchestratorResult<CliSessionFile> {
  let rawText: string;
  try {
    rawText = fs.readFileSync(sessionPath, "utf8");
  } catch {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session file could not be read: "${sessionPath}".`,
      false
    );
  }
  const parsed = parseJsonSafely(rawText);
  if (!parsed.ok) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session file "${sessionPath}" contains malformed JSON.`,
      false
    );
  }
  return validateCliSessionFile(parsed.value, sessionPath);
}

/** Atomically persists a validated `CliSessionFile` via `createNodeFsStorageAdapter`. */
export async function writeCliSessionFileAtomic(
  sessionPath: string,
  session: CliSessionFile
): Promise<OrchestratorResult<void>> {
  const validated = validateCliSessionFile(session, sessionPath);
  if (!validated.ok) {
    return validated;
  }
  const resolvedPath = path.resolve(sessionPath);
  const directory = path.dirname(resolvedPath);
  const filename = path.basename(resolvedPath);

  const storageResult = createNodeFsStorageAdapter(directory);
  if (!storageResult.ok) {
    return storageResult;
  }
  const serialized = `${JSON.stringify(validated.value, null, 2)}\n`;
  return await storageResult.value.writeBytesAtomic(
    filename,
    new TextEncoder().encode(serialized)
  );
}

/**
 * Replays a validated `CliSessionFile` from Turn 0 onto `transport` with zero AI calls,
 * checking `scenario_bundle_hash`, `initialStateHash`, and every checkpoint `stateHash`.
 *
 * @param transport - Connected `EngineTransport` instance.
 * @param session - Validated `CliSessionFile` to replay.
 * @returns Verified checkpoint count and final `EngineStateSummary`, or structured error.
 */
export async function replaySessionOnTransport(
  transport: EngineTransport,
  session: CliSessionFile
): Promise<OrchestratorResult<ReplayVerificationReport>> {
  const initResult = await transport.initMatch(session.scenarioSource, session.matchSeed);
  if (!initResult.ok) {
    return initResult;
  }
  if (initResult.value.scenario_bundle_hash !== session.scenario_bundle_hash) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session scenario_bundle_hash mismatch: expected ${session.scenario_bundle_hash}, loaded scenario produced ${initResult.value.scenario_bundle_hash}.`,
      false
    );
  }
  if (initResult.value.state_hash !== session.initialStateHash) {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      `Replay FAILED at initial state (turn ${initResult.value.turn}): expected state_hash=${session.initialStateHash}, got ${initResult.value.state_hash}.`,
      false
    );
  }

  const checkpointByIndex = new Map<number, string>();
  for (const checkpoint of session.checkpoints) {
    checkpointByIndex.set(checkpoint.afterStreamIndex, checkpoint.stateHash);
  }

  let currentTurn = initResult.value.turn;
  let verifiedCheckpoints = 0;

  for (let i = 0; i < session.replayStream.length; i += 1) {
    const entry = session.replayStream[i]!;
    let resultingStateHash: string;

    if (entry.kind === "action") {
      const applied = await transport.applyAction(entry.action);
      if (!applied.ok) {
        return errorResult(
          "ENGINE_TRANSPORT_ERROR",
          `Replay FAILED at step ${i + 1} (turn ${currentTurn}): ${applied.error.message}`,
          false
        );
      }
      resultingStateHash = applied.value.state_hash;
    } else {
      const ended = await transport.endTurn();
      if (!ended.ok) {
        return errorResult(
          "ENGINE_TRANSPORT_ERROR",
          `Replay FAILED at step ${i + 1} (turn ${currentTurn}): ${ended.error.message}`,
          false
        );
      }
      resultingStateHash = ended.value.state_hash;
      currentTurn = ended.value.next_turn;
    }

    const expectedHash = checkpointByIndex.get(i);
    if (expectedHash !== undefined) {
      if (resultingStateHash !== expectedHash) {
        return errorResult(
          "ENGINE_TRANSPORT_ERROR",
          `Replay FAILED at step ${i + 1} (turn ${currentTurn}): expected state_hash=${expectedHash}, got ${resultingStateHash}.`,
          false
        );
      }
      verifiedCheckpoints += 1;
    }
  }

  const finalSummary = await transport.getStateSummary();
  if (!finalSummary.ok) {
    return finalSummary;
  }
  return okResult({
    verifiedCheckpoints,
    finalSummary: finalSummary.value
  });
}
