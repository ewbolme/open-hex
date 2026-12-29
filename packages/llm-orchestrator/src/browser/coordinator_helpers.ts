/**
 * Pure helper functions supporting `StaffCycleCoordinator` pre-flight validation,
 * limits resolution, fallback telemetry accounting, mid-turn victory detection,
 * plain-language dispatch summaries, and field-targeted `CINV-3` DTO scrubbing
 * (`design.md` §2.3.1).
 */

import type {
  IntelligenceOfficeOutput,
  SectorStatus,
  StandingDirectivesInput,
  StandingDirectivesSnapshot,
  TheaterOperationalOutput,
  TheaterStaffReportOutput,
  TranslatedStage2Output
} from "@open-hex/agent-prompts-and-memory";
import type {
  CommandNodeId,
  FilteredDomainEvent,
  MajorPowerId,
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
import { scrubSecrets, validateOutboundUrl } from "./security.js";
import {
  errorResult,
  isValidMatchSeedHex,
  okResult
} from "./shared_helpers.js";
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

/**
 * Resolves all defaulted runtime limits from a validated `RuntimeOrchestratorConfig`.
 *
 * @param config - Validated runtime orchestrator configuration.
 * @returns Concrete `ResolvedOrchestratorLimits` with every optional ceiling populated.
 */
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

/**
 * Validates shared turn/match execution inputs (`matchId`, `matchSeed`, `config`, and
 * provider adapter presence/kind parity for non-`fallbackOnly` powers) prior to touching
 * engine state.
 *
 * @param input - Shared execution inputs from `runMajorPowerTurn` or `runMatchLoop`.
 * @param bypassProviderChecks - When `true`, skips all provider adapter presence checks.
 * @param fallbackOnlyPowers - Optional per-power map whose `true` entries skip adapter checks.
 * @returns Validated `RuntimeOrchestratorConfig`, or `INVALID_CONFIGURATION`,
 * `INCOMPATIBLE_CONFIG_VERSION`, or `TRANSPORT_SECURITY_VIOLATION` on failure.
 */
export function validateExecutionBaseInputs(
  input: RunExecutionBase,
  bypassProviderChecks: boolean,
  fallbackOnlyPowers?: Readonly<Record<MajorPowerId, boolean>>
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
    for (const [powerId, providerId] of Object.entries(validatedConfig.value.powerProviderMap)) {
      if (fallbackOnlyPowers?.[powerId] === true) {
        continue;
      }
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

/**
 * Reports whether a non-`mock` provider profile targets a canonical loopback endpoint.
 *
 * @param profile - Validated provider profile configuration.
 * @returns `true` when `profile.kind !== "mock"` and `profile.baseUrl` is canonical loopback.
 */
export function isLoopbackProviderProfile(profile: ProviderProfileConfig): boolean {
  if (profile.kind === "mock") {
    return false;
  }
  const urlCheck = validateOutboundUrl(profile.baseUrl);
  return urlCheck.ok && urlCheck.value.isLoopback;
}

/**
 * Resolves the effective concurrency ceiling for `profile`, clamping non-mock loopback
 * endpoints to `LOOPBACK_CONCURRENCY` (`1`).
 *
 * @param profile - Validated provider profile configuration.
 * @returns Positive integer concurrency cap.
 */
export function resolveProviderConcurrency(profile: ProviderProfileConfig): number {
  if (isLoopbackProviderProfile(profile)) {
    return LOOPBACK_CONCURRENCY;
  }
  return profile.maxConcurrency ?? DEFAULT_CLOUD_CONCURRENCY;
}

/**
 * Resolves the effective model ID for `archetype`, ignoring `roleModels` tiering on
 * loopback endpoints to avoid local GPU model swap thrashing.
 *
 * @param profile - Validated provider profile configuration.
 * @param archetype - Active staff role archetype.
 * @returns Model identifier string for outbound calls.
 */
export function resolveSeatModel(
  profile: ProviderProfileConfig,
  archetype: RoleArchetype
): string {
  if (isLoopbackProviderProfile(profile)) {
    return profile.defaultModel;
  }
  return profile.roleModels?.[archetype] ?? profile.defaultModel;
}

/**
 * Resolves the effective `maxOutputTokens` ceiling for `archetype`.
 *
 * @param profile - Validated provider profile configuration.
 * @param archetype - Active staff role archetype.
 * @returns Positive integer output token ceiling.
 */
export function resolveSeatMaxOutputTokens(
  profile: ProviderProfileConfig,
  archetype: RoleArchetype
): number {
  return profile.maxOutputTokensByRole?.[archetype] ?? DEFAULT_MAX_OUTPUT_TOKENS;
}

/**
 * Reports whether an engine event list contains a terminal `victory_triggered` event.
 *
 * @param events - Filtered domain events returned by `applyAction` or `executeTheaterPlan`.
 * @returns `true` when any event has `kind === "victory_triggered"`.
 */
export function hasVictoryTriggeredEvent(events: readonly FilteredDomainEvent[]): boolean {
  return events.some((event) => event.kind === "victory_triggered");
}

/**
 * Reports whether an `OrchestratorError` indicates the match has already ended in victory.
 *
 * @param error - Structured error returned by an `EngineTransport` RPC.
 * @returns `true` when `fowErrorCode` or `validationError.code` equals `"MATCH_ENDED"`.
 */
export function isMatchEndedError(error: OrchestratorError): boolean {
  return (
    error.fowErrorCode === "MATCH_ENDED" ||
    error.validationError?.code === "MATCH_ENDED"
  );
}

/**
 * Creates a zero-initialized `byCause` tally table covering all 12 `FallbackCause` values.
 *
 * @returns Mutable map with every `FallbackCause` initialized to `0`.
 */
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
 *
 * @param records - Role dispatch telemetry records collected during one turn.
 * @param benchmarkMaxFallbackRate - Configured maximum unplanned fallback rate (`0..=1`).
 * @returns Aggregated `FallbackTelemetrySummary`.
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

/**
 * Aggregates per-turn `FallbackTelemetrySummary` records across a multi-turn match loop.
 *
 * @param summaries - Per-turn fallback telemetry summaries.
 * @param benchmarkMaxFallbackRate - Configured maximum unplanned fallback rate (`0..=1`).
 * @returns Match-wide `FallbackTelemetrySummary`.
 */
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

/**
 * Maps a `FallbackCause` into a plain-language reason phrase for player-facing dispatch summaries.
 *
 * @param cause - Machine-readable fallback cause.
 * @returns Plain-language description free of snake_case tokens.
 */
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

/** Converts a raw `SectorStatus` enum value into a plain-language label for player displays. */
function describeSectorStatusPlain(status: SectorStatus): string {
  switch (status) {
    case "advancing":
      return "Advancing";
    case "holding":
      return "Holding steady";
    case "pressured":
      return "Under pressure";
    case "critical":
      return "Critical";
    case "inactive":
      return "Quiet sector";
  }
}

/**
 * Formats a raw `CommandNodeId` (such as `"theater_west"`) into a plain-language theater
 * title (such as `"West Theater"`) for player-facing Staff Dispatch Inspector entries.
 *
 * @param theaterCommandId - Protocol identifier of the theater command node.
 * @returns Human-readable theater display label without raw snake_case tokens.
 */
export function formatTheaterDisplayLabel(theaterCommandId: CommandNodeId): string {
  const rawTokens = theaterCommandId
    .split(/[_-]+/)
    .map((segment) => segment.trim())
    .filter((segment) => segment.length > 0);
  if (rawTokens.length === 0) {
    return "Theater";
  }

  let normalizedTokens = rawTokens;
  if (normalizedTokens.length > 1 && normalizedTokens[0]!.toLowerCase() === "theater") {
    normalizedTokens = normalizedTokens.slice(1);
  }
  const titleWords = normalizedTokens.map(
    (word) => word.charAt(0).toUpperCase() + word.slice(1).toLowerCase()
  );
  if (titleWords[titleWords.length - 1]!.toLowerCase() !== "theater") {
    titleWords.push("Theater");
  }
  return titleWords.join(" ");
}

/**
 * Formats a readable, secret-scrubbed Stage 1 dispatch summary for Cut 16 inspector display.
 *
 * @param theaterCommandId - Theater command node identifier humanized into a plain label.
 * @param report - Validated Stage 1 report when the seat succeeded, or `null` on fallback.
 * @param fallbackCause - Fallback cause when `report === null`.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Plain-language scrubbed dispatch summary.
 */
export function formatStage1DispatchSummary(
  theaterCommandId: CommandNodeId,
  report: TheaterStaffReportOutput | null,
  fallbackCause: FallbackCause | null,
  scrubContext: SecretScrubContext
): string {
  const theaterLabel = formatTheaterDisplayLabel(theaterCommandId);
  if (report !== null) {
    const statusLabel = describeSectorStatusPlain(report.sector_status);
    return scrubSecrets(
      `${theaterLabel} Report — ${statusLabel}: ${report.frontline_assessment}`,
      scrubContext
    );
  }
  if (fallbackCause === "fallback_only_mode") {
    return scrubSecrets(
      `${theaterLabel} Report: standing fallback orders active (no staff report requested).`,
      scrubContext
    );
  }
  const reason = fallbackCause ? describeFallbackCausePlain(fallbackCause) : "unavailable report";
  return scrubSecrets(
    `${theaterLabel} Report: no staff report filed due to ${reason}.`,
    scrubContext
  );
}

/**
 * Formats a readable, secret-scrubbed Stage 2 dispatch summary for Cut 16 inspector display.
 *
 * @param archetype - Strategic staff role archetype.
 * @param summaryBody - Scrubbed narrative summary when succeeded, or `null` on fallback.
 * @param fallbackCause - Fallback cause when `summaryBody` is absent.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Plain-language scrubbed dispatch summary.
 */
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
  if (fallbackCause === "fallback_only_mode") {
    return scrubSecrets(
      `${roleLabel}: operating under standing defensive fallback directives.`,
      scrubContext
    );
  }
  const reason = fallbackCause ? describeFallbackCausePlain(fallbackCause) : "fallback policy";
  return scrubSecrets(
    `${roleLabel}: defensive fallback directives applied due to ${reason}.`,
    scrubContext
  );
}

/**
 * Formats a readable, secret-scrubbed Stage 3 dispatch summary for Cut 16 inspector display.
 *
 * @param theaterCommandId - Theater command node identifier humanized into a plain label.
 * @param commanderSummary - Optional commander narrative summary from the operational plan.
 * @param fallbackCause - Fallback cause when the theater resolved via fallback, or `null`.
 * @param appliedActionsCount - Number of tactical actions committed by `TacticalExecutor`.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Plain-language scrubbed dispatch summary.
 */
export function formatStage3DispatchSummary(
  theaterCommandId: CommandNodeId,
  commanderSummary: string | null,
  fallbackCause: FallbackCause | null,
  appliedActionsCount: number,
  scrubContext: SecretScrubContext
): string {
  const theaterLabel = formatTheaterDisplayLabel(theaterCommandId);
  if (fallbackCause === null) {
    const actionCountPhrase =
      appliedActionsCount === 1
        ? "1 operational action"
        : `${appliedActionsCount} operational actions`;
    const detail =
      commanderSummary && commanderSummary.trim().length > 0
        ? commanderSummary
        : `executed ${actionCountPhrase}.`;
    return scrubSecrets(`${theaterLabel} Operational Plan: ${detail}`, scrubContext);
  }
  if (fallbackCause === "fallback_only_mode") {
    return scrubSecrets(
      `${theaterLabel} Operational Plan: holding assigned positions under standing defensive orders.`,
      scrubContext
    );
  }
  const reason = describeFallbackCausePlain(fallbackCause);
  return scrubSecrets(
    `${theaterLabel} Operational Plan: holding assigned positions after ${reason}.`,
    scrubContext
  );
}

/**
 * Scrubs free-text prose fields on a parsed Stage 1 `TheaterStaffReportOutput` while
 * preserving validated scope IDs and `sector_status` enum values.
 *
 * @param report - Validated Stage 1 staff report DTO.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Copy of `report` with free-text narrative strings redacted.
 */
export function scrubTheaterStaffReportOutput(
  report: TheaterStaffReportOutput,
  scrubContext: SecretScrubContext
): TheaterStaffReportOutput {
  return {
    ...report,
    frontline_assessment: scrubSecrets(report.frontline_assessment, scrubContext),
    logistics_and_supply_summary: scrubSecrets(report.logistics_and_supply_summary, scrubContext),
    enemy_activity_summary: scrubSecrets(report.enemy_activity_summary, scrubContext),
    recommended_priorities: report.recommended_priorities.map((entry) =>
      scrubSecrets(entry, scrubContext)
    ),
    resource_requests: report.resource_requests.map((entry) => scrubSecrets(entry, scrubContext))
  };
}

/**
 * Scrubs free-text analytical prose fields on a parsed `IntelligenceOfficeOutput` while
 * preserving validated scope IDs, `theater_command_id`s, and enum severity/confidence tags.
 *
 * @param output - Validated Stage 2 intelligence office DTO.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Copy of `output` with narrative, rationale, and brief prose redacted.
 */
export function scrubIntelligenceOfficeOutput(
  output: IntelligenceOfficeOutput,
  scrubContext: SecretScrubContext
): IntelligenceOfficeOutput {
  return {
    ...output,
    strategic_intel_summary: scrubSecrets(output.strategic_intel_summary, scrubContext),
    estimated_enemy_spare_resources: scrubSecrets(
      output.estimated_enemy_spare_resources,
      scrubContext
    ),
    inferred_enemy_priorities: output.inferred_enemy_priorities.map((entry) =>
      scrubSecrets(entry, scrubContext)
    ),
    estimated_whereabouts: output.estimated_whereabouts.map((entry) => ({
      ...entry,
      entity_label: scrubSecrets(entry.entity_label, scrubContext),
      estimated_region: scrubSecrets(entry.estimated_region, scrubContext),
      rationale: scrubSecrets(entry.rationale, scrubContext)
    })),
    sector_assessments: output.sector_assessments.map((entry) => ({
      ...entry,
      sector_id: scrubSecrets(entry.sector_id, scrubContext),
      assessment: scrubSecrets(entry.assessment, scrubContext)
    })),
    sector_briefs: output.sector_briefs.map((brief) => ({
      ...brief,
      threat_summary: scrubSecrets(brief.threat_summary, scrubContext),
      priority_targets: brief.priority_targets.map((target) => scrubSecrets(target, scrubContext)),
      suspected_enemy_intent: scrubSecrets(brief.suspected_enemy_intent, scrubContext)
    }))
  };
}

/** Scrubs free-text `objectives_summary` and `constraints` across theater directive entries. */
function scrubTheaterDirectiveEntries<
  Entry extends { readonly objectives_summary: string; readonly constraints: readonly string[] }
>(entries: readonly Entry[], scrubContext: SecretScrubContext): Entry[] {
  return entries.map((entry) => ({
    ...entry,
    objectives_summary: scrubSecrets(entry.objectives_summary, scrubContext),
    constraints: entry.constraints.map((constraint) => scrubSecrets(constraint, scrubContext))
  }));
}

/** Scrubs free-text directive intent, summaries, and constraints on `StandingDirectivesInput`. */
function scrubStandingDirectivesInput(
  directives: StandingDirectivesInput,
  scrubContext: SecretScrubContext
): StandingDirectivesInput {
  return {
    national_intent: scrubSecrets(directives.national_intent, scrubContext),
    theater_directives: scrubTheaterDirectiveEntries(directives.theater_directives, scrubContext)
  };
}

/**
 * Scrubs free-text prose fields on a `StandingDirectivesSnapshot` while preserving validated
 * scope headers, `source`, `theater_command_id`, and `posture_guidance` enum values.
 *
 * @param directives - Standing directives snapshot returned by a `FallbackPolicy`.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Copy of `directives` with narrative fields redacted.
 */
export function scrubStandingDirectivesSnapshot(
  directives: StandingDirectivesSnapshot,
  scrubContext: SecretScrubContext
): StandingDirectivesSnapshot {
  return {
    ...directives,
    fallback_reason:
      directives.fallback_reason === null
        ? null
        : scrubSecrets(directives.fallback_reason, scrubContext),
    national_intent: scrubSecrets(directives.national_intent, scrubContext),
    theater_directives: scrubTheaterDirectiveEntries(directives.theater_directives, scrubContext)
  };
}

/**
 * Scrubs free-text summaries, notes, and standing-directive prose on a parsed
 * `TranslatedStage2Output` while leaving validated `archetype` and `actions` untouched.
 *
 * @param output - Parsed and pre-validated Stage 2 strategic output.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Copy of `output` with narrative text redacted and `TurnAction` payloads intact.
 */
export function scrubTranslatedStage2Output(
  output: TranslatedStage2Output,
  scrubContext: SecretScrubContext
): TranslatedStage2Output {
  return {
    ...output,
    summary: scrubSecrets(output.summary, scrubContext),
    ...(output.industrialOutlook !== undefined
      ? { industrialOutlook: scrubSecrets(output.industrialOutlook, scrubContext) }
      : {}),
    ...(output.standingDirectives !== undefined
      ? { standingDirectives: scrubStandingDirectivesInput(output.standingDirectives, scrubContext) }
      : {}),
    strategicNotes: output.strategicNotes.map((note) => ({
      ...note,
      topic: scrubSecrets(note.topic, scrubContext),
      summary: scrubSecrets(note.summary, scrubContext)
    }))
  };
}

/**
 * Scrubs only free-text planner `notes` inside a `TheaterPlanBundle` while preserving all
 * validated scope headers, posture enums, entity IDs, and objective/mission payloads.
 *
 * @param bundle - Validated Stage 3 `TheaterPlanBundle`.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Copy of `bundle` with optional sub-plan `notes` redacted.
 */
export function scrubTheaterPlanBundle(
  bundle: TheaterPlanBundle,
  scrubContext: SecretScrubContext
): TheaterPlanBundle {
  return {
    operational:
      bundle.operational === null
        ? null
        : {
            ...bundle.operational,
            notes:
              bundle.operational.notes === null
                ? null
                : scrubSecrets(bundle.operational.notes, scrubContext)
          },
    air:
      bundle.air === null
        ? null
        : {
            ...bundle.air,
            notes: bundle.air.notes === null ? null : scrubSecrets(bundle.air.notes, scrubContext)
          },
    naval:
      bundle.naval === null
        ? null
        : {
            ...bundle.naval,
            notes:
              bundle.naval.notes === null ? null : scrubSecrets(bundle.naval.notes, scrubContext)
          }
  };
}

/**
 * Scrubs free-text `commander_summary` and sub-plan `notes` on a validated Stage 3
 * `TheaterOperationalOutput` while leaving all protocol headers and plan IDs untouched.
 *
 * @param output - Validated Stage 3 theater operational output.
 * @param scrubContext - Active `CINV-3` secret scrubbing context.
 * @returns Copy of `output` with free-text fields redacted.
 */
export function scrubTheaterOperationalOutput(
  output: TheaterOperationalOutput,
  scrubContext: SecretScrubContext
): TheaterOperationalOutput {
  return {
    ...output,
    plan_bundle: scrubTheaterPlanBundle(output.plan_bundle, scrubContext),
    commander_summary:
      output.commander_summary === null
        ? null
        : scrubSecrets(output.commander_summary, scrubContext)
  };
}
