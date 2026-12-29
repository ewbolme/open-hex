/**
 * Pure helper functions supporting `StaffCycleCoordinator` pre-flight validation,
 * limits resolution, fallback telemetry accounting, `CINV-2` error detection,
 * mid-turn victory detection, and plain-language dispatch summaries (`design.md` §2.3.1).
 */

import type {
  PromptMemoryError,
  TheaterStaffReportOutput,
  TranslatedStage2Output
} from "@open-hex/agent-prompts-and-memory";
import type {
  CommandNodeId,
  FilteredDomainEvent,
  RoleArchetype,
  TheaterPlanBundle
} from "@open-hex/protocol-types";
import { validateRuntimeConfig } from "./config.js";
import {
  ALL_FALLBACK_CAUSES,
  DEFAULT_BENCHMARK_MAX_FALLBACK_RATE,
  DEFAULT_CLOUD_CONCURRENCY,
  DEFAULT_MAX_OUTPUT_TOKENS,
  DEFAULT_MAX_SEMANTIC_RETRIES,
  DEFAULT_MAX_STAFF_STAGES,
  DEFAULT_MAX_THEATERS_PER_POWER,
  DEFAULT_MAX_TRANSPORT_RETRIES,
  DEFAULT_OUTAGE_CONSECUTIVE_FAILURES,
  DEFAULT_POWER_TOKEN_BUDGET,
  DEFAULT_POWER_TURN_TIMEOUT_MS,
  DEFAULT_RETRY_AFTER_CAP_MS,
  DEFAULT_ROUND_TOKEN_BUDGET,
  DEFAULT_ROUND_TIMEOUT_MS,
  LOOPBACK_CONCURRENCY
} from "./constants.js";
import { scrubJsonValueStrings, scrubSecrets, validateOutboundUrl } from "./security.js";
import { errorResult, isValidMatchSeedHex, okResult } from "./shared_helpers.js";
import type {
  FallbackCause,
  FallbackTelemetrySummary,
  OrchestratorError,
  OrchestratorResult,
  ProviderProfileConfig,
  RoleDispatchRecord,
  RunExecutionBase,
  RuntimeOrchestratorConfig,
  SecretScrubContext
} from "./types.js";

/** Cut 6 error codes representing `CINV-2` isolation or ground-truth taint violations. */
const CINV2_PROMPT_MEMORY_ERROR_CODES: ReadonlySet<string> = new Set([
  "TAINTED_GROUND_TRUTH_FIELD",
  "CROSS_FACTION_ISOLATION_VIOLATION",
  "MEMORY_SCOPE_MISMATCH"
]);

/** Resolved numeric runtime limits with every default applied. */
export interface ResolvedOrchestratorLimits {
  readonly maxTheatersPerPower: number;
  readonly maxStaffStages: number;
  readonly powerTurnTimeoutMs: number;
  readonly roundTimeoutMs: number;
  readonly powerTokenBudget: number;
  readonly roundTokenBudget: number;
  readonly maxSemanticRetries: number;
  readonly maxTransportRetries: number;
  readonly retryAfterCapMs: number;
  readonly outageConsecutiveFailures: number;
  readonly benchmarkMaxFallbackRate: number;
}

/** Resolves all defaulted runtime limits from a validated `RuntimeOrchestratorConfig`. */
export function resolveEffectiveLimits(
  config: RuntimeOrchestratorConfig
): ResolvedOrchestratorLimits {
  const limits = config.limits ?? {};
  return {
    maxTheatersPerPower: limits.maxTheatersPerPower ?? DEFAULT_MAX_THEATERS_PER_POWER,
    maxStaffStages: limits.maxStaffStages ?? DEFAULT_MAX_STAFF_STAGES,
    powerTurnTimeoutMs: limits.powerTurnTimeoutMs ?? DEFAULT_POWER_TURN_TIMEOUT_MS,
    roundTimeoutMs: limits.roundTimeoutMs ?? DEFAULT_ROUND_TIMEOUT_MS,
    powerTokenBudget: limits.powerTokenBudget ?? DEFAULT_POWER_TOKEN_BUDGET,
    roundTokenBudget: limits.roundTokenBudget ?? DEFAULT_ROUND_TOKEN_BUDGET,
    maxSemanticRetries: limits.maxSemanticRetries ?? DEFAULT_MAX_SEMANTIC_RETRIES,
    maxTransportRetries: limits.maxTransportRetries ?? DEFAULT_MAX_TRANSPORT_RETRIES,
    retryAfterCapMs: limits.retryAfterCapMs ?? DEFAULT_RETRY_AFTER_CAP_MS,
    outageConsecutiveFailures:
      limits.outageConsecutiveFailures ?? DEFAULT_OUTAGE_CONSECUTIVE_FAILURES,
    benchmarkMaxFallbackRate:
      limits.benchmarkMaxFallbackRate ?? DEFAULT_BENCHMARK_MAX_FALLBACK_RATE
  };
}

/** Validates shared turn/match execution inputs prior to touching engine state. */
export function validateExecutionBaseInputs(
  input: RunExecutionBase,
  bypassProviderChecks: boolean
): OrchestratorResult<RuntimeOrchestratorConfig> {
  if (typeof input.matchId !== "string" || input.matchId.trim().length === 0) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "matchId must be a non-empty string.",
      false
    );
  }
  if (!isValidMatchSeedHex(input.matchSeed)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "matchSeed must be a 16-character lowercase hexadecimal string.",
      false
    );
  }
  const validatedConfig = validateRuntimeConfig(input.config);
  if (!validatedConfig.ok) {
    return validatedConfig;
  }

  if (!bypassProviderChecks) {
    for (const providerId of Object.values(validatedConfig.value.powerProviderMap)) {
      const profile = validatedConfig.value.providers[providerId];
      const adapter = input.providers?.[providerId];
      if (!profile || !adapter) {
        return errorResult(
          "INVALID_CONFIGURATION",
          `Missing provider adapter for configured provider "${providerId}".`,
          false
        );
      }
      if (adapter.kind !== profile.kind) {
        return errorResult(
          "INVALID_CONFIGURATION",
          `Provider adapter "${providerId}" kind "${adapter.kind}" does not match configured kind "${profile.kind}".`,
          false
        );
      }
    }
  }

  return validatedConfig;
}

/** Reports whether a provider profile targets a canonical loopback endpoint (non-`mock`). */
export function isLoopbackProviderProfile(profile: ProviderProfileConfig): boolean {
  if (profile.kind === "mock") {
    return false;
  }
  const urlCheck = validateOutboundUrl(profile.baseUrl);
  return urlCheck.ok && urlCheck.value.isLoopback;
}

/** Resolves effective concurrency limit, clamping non-mock loopback profiles to `LOOPBACK_CONCURRENCY`. */
export function resolveProviderConcurrency(profile: ProviderProfileConfig): number {
  if (isLoopbackProviderProfile(profile)) {
    return LOOPBACK_CONCURRENCY;
  }
  return profile.maxConcurrency ?? DEFAULT_CLOUD_CONCURRENCY;
}

/** Resolves effective model ID for `archetype`, ignoring `roleModels` tiering on loopback endpoints. */
export function resolveSeatModel(
  profile: ProviderProfileConfig,
  archetype: RoleArchetype
): string {
  if (isLoopbackProviderProfile(profile)) {
    return profile.defaultModel;
  }
  return profile.roleModels?.[archetype] ?? profile.defaultModel;
}

/** Resolves effective `maxOutputTokens` ceiling for `archetype`. */
export function resolveSeatMaxOutputTokens(
  profile: ProviderProfileConfig,
  archetype: RoleArchetype
): number {
  return profile.maxOutputTokensByRole?.[archetype] ?? DEFAULT_MAX_OUTPUT_TOKENS;
}

/** Reports whether a Cut 6 error indicates a `CINV-2` taint or cross-faction isolation violation. */
export function isCinv2PromptMemoryError(promptError: PromptMemoryError): boolean {
  return CINV2_PROMPT_MEMORY_ERROR_CODES.has(promptError.code);
}

/** Reports whether an event list contains a `victory_triggered` terminal event. */
export function hasVictoryTriggeredEvent(events: readonly FilteredDomainEvent[]): boolean {
  return events.some((event) => event.kind === "victory_triggered");
}

/** Reports whether an `OrchestratorError` indicates the match has already ended in victory. */
export function isMatchEndedError(error: OrchestratorError): boolean {
  return (
    error.fowErrorCode === "MATCH_ENDED" ||
    error.validationError?.code === "MATCH_ENDED"
  );
}

/** Creates a zero-initialized `byCause` tally table covering all 12 `FallbackCause` values. */
export function createEmptyByCauseRecord(): Record<FallbackCause, number> {
  const counts = {} as Record<FallbackCause, number>;
  for (const cause of ALL_FALLBACK_CAUSES) {
    counts[cause] = 0;
  }
  return counts;
}

/**
 * Computes `FallbackTelemetrySummary` across `records`, excluding intentional
 * `fallback_only_mode` seats from `fallbackRoleSeats`, `fallbackRate`, and `benchmarkInvalidated`.
 */
export function computeFallbackTelemetrySummary(
  records: readonly RoleDispatchRecord[],
  benchmarkMaxFallbackRate: number
): FallbackTelemetrySummary {
  const byCause = createEmptyByCauseRecord();
  let unplannedFallbacks = 0;

  for (const record of records) {
    if (record.status === "fallback" && record.fallbackCause !== null) {
      byCause[record.fallbackCause] += 1;
      if (record.fallbackCause !== "fallback_only_mode") {
        unplannedFallbacks += 1;
      }
    }
  }

  const totalRoleSeats = records.length;
  const nonFallbackOnlySeats = totalRoleSeats - byCause.fallback_only_mode;
  const fallbackRate =
    nonFallbackOnlySeats <= 0 ? 0 : unplannedFallbacks / nonFallbackOnlySeats;
  const benchmarkInvalidated =
    nonFallbackOnlySeats > 0 && fallbackRate > benchmarkMaxFallbackRate;

  return {
    totalRoleSeats,
    fallbackRoleSeats: unplannedFallbacks,
    fallbackRate,
    byCause,
    benchmarkInvalidated
  };
}

/** Aggregates per-turn `FallbackTelemetrySummary` records across an entire match loop. */
export function aggregateFallbackTelemetrySummaries(
  summaries: readonly FallbackTelemetrySummary[],
  benchmarkMaxFallbackRate: number
): FallbackTelemetrySummary {
  const byCause = createEmptyByCauseRecord();
  let totalRoleSeats = 0;
  let fallbackRoleSeats = 0;

  for (const summary of summaries) {
    totalRoleSeats += summary.totalRoleSeats;
    fallbackRoleSeats += summary.fallbackRoleSeats;
    for (const cause of ALL_FALLBACK_CAUSES) {
      byCause[cause] += summary.byCause[cause];
    }
  }

  const nonFallbackOnlySeats = totalRoleSeats - byCause.fallback_only_mode;
  const fallbackRate =
    nonFallbackOnlySeats <= 0 ? 0 : fallbackRoleSeats / nonFallbackOnlySeats;
  const benchmarkInvalidated =
    nonFallbackOnlySeats > 0 && fallbackRate > benchmarkMaxFallbackRate;

  return {
    totalRoleSeats,
    fallbackRoleSeats,
    fallbackRate,
    byCause,
    benchmarkInvalidated
  };
}

/** Maps a `FallbackCause` into a plain-language reason phrase for player-facing dispatch summaries. */
export function describeFallbackCausePlain(cause: FallbackCause): string {
  switch (cause) {
    case "fallback_only_mode":
      return "standard defensive orders";
    case "timeout":
      return "turn deadline exceeded";
    case "budget_exceeded":
      return "token budget limit reached";
    case "outage_short_circuit":
      return "provider outage";
    case "provider_refusal":
      return "provider safety refusal";
    case "provider_terminal_error":
      return "provider configuration or authentication error";
    case "provider_transient_exhausted":
      return "repeated provider connectivity failures";
    case "stage3_subtree_invalid":
      return "invalid theater command assignments";
    case "stage2_action_illegal":
      return "invalid strategic orders";
    case "schema_validation_failed":
      return "malformed staff output";
    case "semantic_retry_exhausted":
      return "repeated staff output validation errors";
    case "aborted":
      return "operation canceled";
  }
}

/** Formats a readable, secret-scrubbed Stage 1 dispatch summary for Cut 16 inspector display. */
export function formatStage1DispatchSummary(
  theaterCommandId: CommandNodeId,
  report: TheaterStaffReportOutput | null,
  fallbackCause: FallbackCause | null,
  scrubContext: SecretScrubContext
): string {
  if (report !== null) {
    return scrubSecrets(
      `Theater ${theaterCommandId} Report (${report.sector_status}): ${report.frontline_assessment}`,
      scrubContext
    );
  }
  const reason = fallbackCause ? describeFallbackCausePlain(fallbackCause) : "unavailable report";
  return scrubSecrets(
    `Theater ${theaterCommandId} Report: no staff report filed due to ${reason}.`,
    scrubContext
  );
}

/** Formats a readable, secret-scrubbed Stage 2 dispatch summary for Cut 16 inspector display. */
export function formatStage2DispatchSummary(
  archetype: "intelligence_office" | "civilian_leadership" | "high_command",
  summaryBody: string | null,
  fallbackCause: FallbackCause | null,
  scrubContext: SecretScrubContext
): string {
  const roleLabel =
    archetype === "intelligence_office"
      ? "Intelligence Office"
      : archetype === "civilian_leadership"
        ? "Civilian Leadership"
        : "High Command";
  if (summaryBody !== null && summaryBody.trim().length > 0) {
    return scrubSecrets(`${roleLabel}: ${summaryBody}`, scrubContext);
  }
  const reason = fallbackCause ? describeFallbackCausePlain(fallbackCause) : "fallback policy";
  return scrubSecrets(
    `${roleLabel}: defensive fallback directives applied due to ${reason}.`,
    scrubContext
  );
}

/** Formats a readable, secret-scrubbed Stage 3 dispatch summary for Cut 16 inspector display. */
export function formatStage3DispatchSummary(
  theaterCommandId: CommandNodeId,
  commanderSummary: string | null,
  fallbackCause: FallbackCause | null,
  appliedActionsCount: number,
  scrubContext: SecretScrubContext
): string {
  if (fallbackCause === null) {
    const detail =
      commanderSummary && commanderSummary.trim().length > 0
        ? commanderSummary
        : `executed ${appliedActionsCount} operational action(s).`;
    return scrubSecrets(`Theater ${theaterCommandId} Operational Plan: ${detail}`, scrubContext);
  }
  const reason = describeFallbackCausePlain(fallbackCause);
  return scrubSecrets(
    `Theater ${theaterCommandId} Operational Plan: holding assigned positions after ${reason}.`,
    scrubContext
  );
}

/** Recursively scrubs every string field inside a parsed Stage 2 translated output. */
export function scrubTranslatedStage2Output(
  output: TranslatedStage2Output,
  scrubContext: SecretScrubContext
): TranslatedStage2Output {
  return scrubJsonValueStrings(output, scrubContext);
}

/** Recursively scrubs every string field inside a `TheaterPlanBundle`. */
export function scrubTheaterPlanBundle(
  bundle: TheaterPlanBundle,
  scrubContext: SecretScrubContext
): TheaterPlanBundle {
  return scrubJsonValueStrings(bundle, scrubContext);
}
