/**
 * Atomic `CliSessionFile` persistence via `NodeFsStorageAdapter`, turn outcome
 * accumulation, and deterministic Turn-0 action-only replay parity verification
 * (`design.md` §2.2.4, §2.3.5; covers `G-6`, `INV-2`).
 */

import path from "node:path";
import type { EngineStateSummary, MajorPowerId } from "@open-hex/protocol-types";
import {
  type CliReplayStreamEntry,
  type CliSessionCheckpoint,
  type CliSessionFile,
  type EngineTransport,
  MAX_SINGLE_FILE_BYTES,
  type OrchestratorResult,
  type PowerTurnMemoryState,
  type PowerTurnOutcome,
  type RoleDispatchRecord,
  type StaffDispatchEntry
} from "@open-hex/llm-orchestrator";
import { errorResult, okResult, parseJsonSafely } from "../../dist/browser/shared_helpers.js";
import { validateCliSessionFile } from "./cli_session_validation.js";
import { createNodeFsStorageAdapter } from "./fs_storage.js";
import { readBoundedRegularUtf8File } from "./node_utils.js";

export { validateCliSessionFile };

/** Maximum permitted size in bytes for operator session JSON files (64 MiB). */
const MAX_SESSION_FILE_BYTES = MAX_SINGLE_FILE_BYTES;

/** Detailed replay parity report returned by `replaySessionOnTransport`. */
export interface ReplayVerificationReport {
  readonly verifiedCheckpoints: number;
  readonly finalSummary: EngineStateSummary;
}

/**
 * Reads a regular bounded `CliSessionFile` from disk and validates it fail-closed
 * without reflecting raw malformed JSON syntax excerpts into operator errors.
 *
 * @param sessionPath - Filesystem path to the persisted `.session.json` file.
 * @returns Validated `CliSessionFile` on success, or `SESSION_INTEGRITY_ERROR` on unreadable,
 * oversized, non-regular, malformed, or schema-invalid session files.
 */
export function readAndValidateCliSessionFile(
  sessionPath: string
): OrchestratorResult<CliSessionFile> {
  const fileTextResult = readBoundedRegularUtf8File(
    sessionPath,
    MAX_SESSION_FILE_BYTES,
    "SESSION_INTEGRITY_ERROR",
    "Session file"
  );
  if (!fileTextResult.ok) {
    return fileTextResult;
  }
  const parsed = parseJsonSafely(fileTextResult.value);
  if (!parsed.ok) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session file "${sessionPath}" contains malformed JSON.`,
      false
    );
  }
  return validateCliSessionFile(parsed.value, sessionPath);
}

/**
 * Validates `session` fail-closed and persists it atomically to `sessionPath` through
 * `createNodeFsStorageAdapter` (`"wx"` staging, `fsync`, and atomic rename).
 *
 * @param sessionPath - Destination filesystem path for the persisted session JSON file.
 * @param session - Candidate `CliSessionFile` payload to validate and write.
 * @returns `{ ok: true, value: undefined }` on success, `SESSION_INTEGRITY_ERROR` if `session`
 * violates schema or credential guards, or `STORAGE_IO_ERROR` on filesystem write failures.
 */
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
 * Appends committed actions, optional `end_turn`, checkpoint (strictly when new stream
 * entries were appended), updated memory, dispatches, and telemetry from one `PowerTurnOutcome`.
 *
 * @param replayStream - Mutable replay stream array accumulated for the session.
 * @param checkpoints - Mutable strictly-increasing checkpoint array for the session.
 * @param sealedMemories - Mutable per-power memory state map updated in place.
 * @param staffDispatches - Mutable scrubbed staff dispatch history array.
 * @param roleTelemetry - Mutable scrubbed role dispatch telemetry array.
 * @param outcome - Completed `PowerTurnOutcome` returned by the coordinator.
 */
export function applyTurnOutcomeToSession(
  replayStream: CliReplayStreamEntry[],
  checkpoints: CliSessionCheckpoint[],
  sealedMemories: Record<MajorPowerId, PowerTurnMemoryState>,
  staffDispatches: StaffDispatchEntry[],
  roleTelemetry: RoleDispatchRecord[],
  outcome: PowerTurnOutcome
): void {
  const previousLength = replayStream.length;
  for (const action of outcome.committedStage2Actions) {
    replayStream.push({ kind: "action", action });
  }
  for (const action of outcome.committedStage3Actions) {
    replayStream.push({ kind: "action", action });
  }
  if (outcome.endTurnResult !== null) {
    replayStream.push({ kind: "end_turn" });
  }
  if (replayStream.length > previousLength) {
    checkpoints.push({
      afterStreamIndex: replayStream.length - 1,
      stateHash: outcome.finalStateHash
    });
  }
  sealedMemories[outcome.majorPowerId] = outcome.updatedMemory;
  staffDispatches.push(...outcome.staffDispatches);
  roleTelemetry.push(...outcome.roleTelemetry);
}

/**
 * Replays a validated `CliSessionFile` from Turn 0 onto `transport` with zero AI calls,
 * checking `scenario_bundle_hash`, `initialStateHash`, and every checkpoint `stateHash`.
 *
 * @param transport - Connected `EngineTransport` instance.
 * @param session - Validated `CliSessionFile` to replay.
 * @returns Verified checkpoint count and final `EngineStateSummary`, or structured error
 * (`SESSION_INTEGRITY_ERROR` on bundle hash mismatch, `ENGINE_TRANSPORT_ERROR` on replay divergence).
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
