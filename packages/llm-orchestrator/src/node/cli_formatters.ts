/**
 * Deterministic `open-hex-cli` exit-code mapping, scrubbed operator error formatting,
 * pluralized count helpers, and human-readable plain-text output formatters
 * (`design.md` §2.3.5; covers `G-6`, `INV-1`, `INV-2`).
 */

import type { EngineStateSummary, FowView } from "@open-hex/protocol-types";
import {
  type FallbackCause,
  type OrchestratorError,
  type OrchestratorErrorCode,
  type SecretScrubContext,
  scrubSecrets
} from "@open-hex/llm-orchestrator";
import { describeFallbackCausePlain } from "../../dist/browser/coordinator_helpers.js";
import { compareCodePoints } from "../../dist/browser/shared_helpers.js";

/** Normalized I/O sink wrapper used across all `open-hex-cli` subcommand handlers. */
export interface ResolvedCliIo {
  readonly stdout: (line: string) => void;
  readonly stderr: (line: string) => void;
  readonly env: Readonly<Record<string, string | undefined>>;
  readonly cwd: string;
  readonly signal?: AbortSignal;
}

/** Error codes mapped to CLI Exit Code `2` per `design.md` §2.3.5. */
const EXIT_TWO_ERROR_CODES: ReadonlySet<OrchestratorErrorCode> = new Set([
  "INCOMPATIBLE_CONFIG_VERSION",
  "INVALID_CONFIGURATION",
  "ABI_VERSION_MISMATCH",
  "TRANSPORT_SECURITY_VIOLATION",
  "ACTION_VALIDATION_FAILED",
  "SESSION_INTEGRITY_ERROR",
  "SCENARIO_ARCHIVE_ERROR"
]);

/**
 * Maps an `OrchestratorErrorCode` to its deterministic `open-hex-cli` non-zero exit code (`1`–`4`).
 *
 * Returns `4` for launcher port bind conflicts, `3` for benchmark fallback threshold breaches,
 * `2` for invalid flags/config/session/action/archive/ABI errors, and `1` for runtime, engine,
 * storage I/O, replay divergence, or abort errors.
 *
 * @param code - Machine-readable `OrchestratorErrorCode` describing the failure.
 * @returns Deterministic process exit code in `1..=4`.
 */
export function mapErrorCodeToExitCode(code: OrchestratorErrorCode): number {
  if (code === "LAUNCHER_BIND_FAILED") {
    return 4;
  }
  if (code === "BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED") {
    return 3;
  }
  if (EXIT_TWO_ERROR_CODES.has(code)) {
    return 2;
  }
  return 1;
}

/**
 * Formats an operator-facing error line scrubbed of any configured secrets and augmented
 * with actionable remediation hints per `design.md` §2.3.5.
 *
 * @param error - Structured `OrchestratorError` to format.
 * @param scrubContext - Secret context used for `CINV-3` redaction before printing.
 * @returns Single scrubbed human-readable error message line.
 */
export function formatOperatorErrorLine(
  error: OrchestratorError,
  scrubContext: SecretScrubContext
): string {
  const safeMessage = scrubSecrets(error.message, scrubContext);
  if (error.code === "LAUNCHER_BIND_FAILED") {
    return `${safeMessage} — retry with --port <1024..=65535>`;
  }
  if (error.code === "SESSION_INTEGRITY_ERROR") {
    return `Session error: ${safeMessage}`;
  }
  if (
    error.code === "INVALID_CONFIGURATION" ||
    error.code === "INCOMPATIBLE_CONFIG_VERSION" ||
    error.code === "TRANSPORT_SECURITY_VIOLATION"
  ) {
    return `Config error: ${safeMessage}`;
  }
  if (error.code === "ENGINE_PROCESS_CRASHED" || error.code === "ENGINE_TRANSPORT_ERROR") {
    return `Engine error: ${safeMessage} — verify --engine-bin or rebuild target/release/open-hex-stdio-host`;
  }
  return `Error (${error.code}): ${safeMessage}`;
}

/**
 * Emits a scrubbed operator-facing error message to `io.stderr` and returns its exit code (`1`–`4`).
 *
 * @param io - Resolved CLI I/O sinks.
 * @param error - Structured `OrchestratorError` to display.
 * @param scrubContext - Optional secret context redacted prior to emission.
 * @returns Deterministic non-zero exit code (`1`–`4`).
 */
export function emitErrorAndExitCode(
  io: ResolvedCliIo,
  error: OrchestratorError,
  scrubContext: SecretScrubContext = {}
): number {
  io.stderr(formatOperatorErrorLine(error, scrubContext));
  return mapErrorCodeToExitCode(error.code);
}

/**
 * Formats an integer count with singular or plural noun phrasing (e.g. `"1 checkpoint"` vs `"2 checkpoints"`).
 *
 * @param count - Non-negative item count.
 * @param singularNoun - Singular noun label.
 * @param pluralNoun - Optional irregular plural form (defaults to `${singularNoun}s`).
 * @returns Formatted `"<count> <noun>"` string.
 */
export function formatCountLabel(
  count: number,
  singularNoun: string,
  pluralNoun = `${singularNoun}s`
): string {
  return `${count} ${count === 1 ? singularNoun : pluralNoun}`;
}

/**
 * Formats player-visible `inspect` state across grouped human-readable lines without leaking
 * any unspotted enemy units or hidden ground truth (`INV-1`).
 *
 * @param summary - Authoritative state summary supplying `state_hash`.
 * @param view - Player-visible `FowView` for the inspected side.
 * @returns Ordered array of readable plain-text summary lines.
 */
export function formatInspectPlainLines(
  summary: EngineStateSummary,
  view: FowView
): readonly string[] {
  const friendlyUnits = Object.values(view.friendly_ground_units)
    .sort((left, right) => compareCodePoints(left.unit_id, right.unit_id))
    .map((unit) => {
      const locationText =
        unit.location.kind === "land_hex"
          ? `@(${unit.location.coord.x},${unit.location.coord.y})`
          : `(embarked:${unit.location.task_force_id})`;
      return `${unit.unit_id} ${locationText}`;
    });
  const spottedContacts = Object.values(view.spotted_ground_units)
    .sort((left, right) => compareCodePoints(left.unit_id, right.unit_id))
    .map((contact) => `contact: ${contact.unit_type_id} @(${contact.hex.x},${contact.hex.y})`);

  const lines: string[] = [
    `Turn ${view.turn} [${view.viewing_side}/${view.active_power}] state_hash=${summary.state_hash} visible hexes=${view.hexes.length}`
  ];
  if (friendlyUnits.length > 0) {
    lines.push(`Friendly units: ${friendlyUnits.join(" | ")}`);
  }
  if (spottedContacts.length > 0) {
    lines.push(`Spotted contacts: ${spottedContacts.join(" | ")}`);
  }
  return lines;
}

/**
 * Identifies the most frequent unplanned `FallbackCause` in `byCause` formatted in plain language.
 *
 * @param byCause - Per-cause fallback counts from `FallbackTelemetrySummary`.
 * @returns Plain-language dominant failure description for Exit `3` benchmark diagnostics.
 */
export function findDominantFallbackCause(
  byCause: Readonly<Record<FallbackCause, number>>
): string {
  let dominantCause: FallbackCause | null = null;
  let maxCount = 0;
  for (const [cause, count] of Object.entries(byCause) as [FallbackCause, number][]) {
    if (cause === "fallback_only_mode") {
      continue;
    }
    if (count > maxCount) {
      maxCount = count;
      dominantCause = cause;
    }
  }
  return dominantCause ? describeFallbackCausePlain(dominantCause) : "provider fallback";
}
