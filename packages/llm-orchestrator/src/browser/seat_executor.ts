/**
 * Single-seat LLM dispatch loop integrating `ProviderRuntimeState` 3-state circuit
 * breakers, abort-aware concurrency semaphores, atomic dual-ceiling token budgeting,
 * bounded transport retries with clamped `Retry-After`, KV-cache-preserving semantic
 * retries (`REV-037`), and cumulative `RoleDispatchRecord` telemetry (`design.md` §2.3.1–§2.3.2).
 */

import {
  type AssembledPrompt,
  type PromptMemoryResult,
  type RetryErrorFeedback,
  type RetryErrorItem,
  computeSha256Hex
} from "@open-hex/agent-prompts-and-memory";
import type {
  CommandNodeId,
  MajorPowerId,
  RoleArchetype,
  RoleId,
  SideId,
  StaffStagePhase,
  StageId
} from "@open-hex/protocol-types";
import {
  type ResolvedOrchestratorLimits,
  isCinv2PromptMemoryError,
  resolveProviderConcurrency,
  resolveSeatMaxOutputTokens,
  resolveSeatModel
} from "./coordinator_helpers.js";
import {
  type InternalProviderRuntimeState,
  type TokenReservationLease,
  TurnTokenBudgetTracker,
  getProviderCircuitBreaker,
  getProviderSemaphore
} from "./runtime_state.js";
import { scrubSecrets } from "./security.js";
import {
  defaultAbortableSleep,
  estimateTokensFromText
} from "./shared_helpers.js";
import type {
  CorrelationContext,
  FallbackCause,
  LlmCallResponse,
  LlmProviderAdapter,
  LlmTokenUsage,
  OrchestratorError,
  ProviderProfileConfig,
  RoleDispatchRecord,
  SecretScrubContext
} from "./types.js";

/** Result of validating one parsed LLM response against Cut 6 schemas and engine rules. */
export type SeatOutputValidation<Parsed> =
  | { readonly kind: "valid"; readonly parsed: Parsed }
  | {
      readonly kind: "retryable_semantic";
      readonly cause: FallbackCause;
      readonly feedbackItems: readonly RetryErrorItem[];
      readonly errorSummary: string;
    }
  | { readonly kind: "fatal_cinv2"; readonly message: string }
  | { readonly kind: "fatal_engine"; readonly error: OrchestratorError }
  | { readonly kind: "victory" };

/** Outcome returned by `executeRoleSeat` to the turn coordinator. */
export type SeatExecutionOutcome<Parsed> =
  | {
      readonly kind: "succeeded";
      readonly parsed: Parsed;
      readonly record: RoleDispatchRecord;
    }
  | {
      readonly kind: "fallback";
      readonly cause: FallbackCause;
      readonly turnLevelCause: FallbackCause | null;
      readonly record: RoleDispatchRecord;
    }
  | { readonly kind: "aborted" }
  | { readonly kind: "fatal_cinv2"; readonly message: string }
  | { readonly kind: "fatal_engine"; readonly error: OrchestratorError }
  | { readonly kind: "victory" };

/** Inputs configuring one role seat execution inside `StaffCycleCoordinator`. */
export interface ExecuteRoleSeatInput<Parsed> {
  readonly matchId: string;
  readonly turn: number;
  readonly sideId: SideId;
  readonly majorPowerId: MajorPowerId;
  readonly stageId: StageId;
  readonly phase: StaffStagePhase;
  readonly roleId: RoleId;
  readonly archetype: RoleArchetype;
  readonly theaterCommandId: CommandNodeId | null;
  readonly schemaName: string;
  readonly profile: ProviderProfileConfig;
  readonly adapter: LlmProviderAdapter;
  readonly runtimeState: InternalProviderRuntimeState;
  readonly tokenBudget: TurnTokenBudgetTracker;
  readonly limits: ResolvedOrchestratorLimits;
  readonly externalSignal?: AbortSignal;
  readonly llmBarrierSignal: AbortSignal;
  readonly scrubContext: SecretScrubContext;
  readonly jitterFn?: (attempt: number, baseDelayMs: number) => number;
  readonly sleepFn?: (ms: number, signal: AbortSignal) => Promise<void>;
  readonly onTelemetry?: (record: RoleDispatchRecord) => void;
  readonly buildPrompt: (
    retryFeedback: RetryErrorFeedback | null
  ) => PromptMemoryResult<AssembledPrompt>;
  readonly validateOutput: (
    rawText: string,
    finishReason: LlmCallResponse["finishReason"]
  ) => Promise<SeatOutputValidation<Parsed>>;
}

/** Mutable counters accumulated across all semantic and transport attempts of one role seat. */
interface SeatAccumulators {
  attempts: number;
  transportRetries: number;
  inputTokens: number;
  outputTokens: number;
  cachedInputTokens: number;
  latencyMs: number;
  schemaHash: string;
  promptStaticHash: string;
}

/** Acquires provider semaphore permit and atomic token reservation, waiting for reconciliation if viable. */
async function acquirePermitAndTokenReservation(
  semaphore: ReturnType<typeof getProviderSemaphore>,
  tokenBudget: TurnTokenBudgetTracker,
  reservationTokens: number,
  combinedSignal: AbortSignal
): Promise<
  | { readonly kind: "acquired"; readonly releasePermit: () => void; readonly lease: TokenReservationLease }
  | { readonly kind: "budget_exceeded" }
  | { readonly kind: "aborted" }
> {
  while (true) {
    const permitResult = await semaphore.acquire(combinedSignal);
    if (!permitResult.ok) {
      return { kind: "aborted" };
    }
    const releasePermit = permitResult.value;
    const reserveAttempt = tokenBudget.tryReserve(reservationTokens);
    if (reserveAttempt.kind === "reserved") {
      return { kind: "acquired", releasePermit, lease: reserveAttempt.lease };
    }
    // Always release semaphore before waiting or failing so sibling calls can complete and reconcile.
    releasePermit();
    if (reserveAttempt.kind === "exceeded") {
      return { kind: "budget_exceeded" };
    }
    const waitResult = await tokenBudget.waitForReconcile(combinedSignal);
    if (!waitResult.ok) {
      return { kind: "aborted" };
    }
  }
}

/** Computes bounded retry backoff delay, honoring clamped `Retry-After` when supplied. */
function computeTransportBackoffMs(
  transportAttempt: number,
  retryAfterMs: number | undefined,
  retryAfterCapMs: number,
  jitterFn?: (attempt: number, baseDelayMs: number) => number
): number {
  if (retryAfterMs !== undefined) {
    return Math.min(Math.max(0, retryAfterMs), retryAfterCapMs);
  }
  const baseDelayMs = Math.min(250 * Math.pow(2, transportAttempt), Math.max(250, retryAfterCapMs));
  const rawJittered = jitterFn
    ? jitterFn(transportAttempt, baseDelayMs)
    : Math.floor(baseDelayMs * (0.5 + Math.random() * 0.5));
  return Math.min(Math.max(0, rawJittered), retryAfterCapMs);
}

/** Builds and emits one cumulative `RoleDispatchRecord` for a completed or fallback seat. */
export function buildAndEmitSeatRecord(
  input: {
    readonly matchId: string;
    readonly turn: number;
    readonly majorPowerId: MajorPowerId;
    readonly stageId: StageId;
    readonly roleId: RoleId;
    readonly archetype: RoleArchetype;
    readonly providerId: string;
    readonly model: string;
    readonly scrubContext: SecretScrubContext;
    readonly onTelemetry?: (record: RoleDispatchRecord) => void;
  },
  accumulators: SeatAccumulators,
  status: "succeeded" | "fallback",
  fallbackCause: FallbackCause | null,
  rawErrorSummary: string | null
): RoleDispatchRecord {
  const correlation: CorrelationContext = {
    match_id: input.matchId,
    turn_seq: input.turn,
    major_power_id: input.majorPowerId,
    stage_id: input.stageId,
    role_id: input.roleId,
    attempt: accumulators.attempts
  };
  const usage: LlmTokenUsage = {
    inputTokens: accumulators.inputTokens,
    outputTokens: accumulators.outputTokens,
    cachedInputTokens: accumulators.cachedInputTokens
  };
  const record: RoleDispatchRecord = {
    correlation,
    archetype: input.archetype,
    providerId: input.providerId,
    model: input.model,
    schemaHash: accumulators.schemaHash,
    promptStaticHash: accumulators.promptStaticHash,
    status,
    attempts: accumulators.attempts,
    transportRetries: accumulators.transportRetries,
    fallbackCause,
    usage,
    latencyMs: accumulators.latencyMs,
    redactedErrorSummary:
      rawErrorSummary === null ? null : scrubSecrets(rawErrorSummary, input.scrubContext)
  };
  input.onTelemetry?.(record);
  return record;
}

/** Creates a zero-attempt fallback `RoleDispatchRecord` for bypassed or `fallback_only_mode` seats. */
export function emitBypassedSeatRecord(input: {
  readonly matchId: string;
  readonly turn: number;
  readonly majorPowerId: MajorPowerId;
  readonly stageId: StageId;
  readonly roleId: RoleId;
  readonly archetype: RoleArchetype;
  readonly providerId: string;
  readonly model: string;
  readonly cause: FallbackCause;
  readonly errorSummary: string;
  readonly scrubContext: SecretScrubContext;
  readonly onTelemetry?: (record: RoleDispatchRecord) => void;
}): RoleDispatchRecord {
  const zeroDigest = "0".repeat(64);
  return buildAndEmitSeatRecord(
    input,
    {
      attempts: 0,
      transportRetries: 0,
      inputTokens: 0,
      outputTokens: 0,
      cachedInputTokens: 0,
      latencyMs: 0,
      schemaHash: zeroDigest,
      promptStaticHash: zeroDigest
    },
    "fallback",
    input.cause,
    input.errorSummary
  );
}

/** Executes the bounded transport retry loop for one assembled prompt. */
async function invokeWithTransportRetries<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  assembled: AssembledPrompt,
  model: string,
  maxOutputTokens: number,
  accumulators: SeatAccumulators
): Promise<
  | { readonly kind: "response"; readonly response: LlmCallResponse }
  | { readonly kind: "aborted" }
  | {
      readonly kind: "fallback";
      readonly cause: FallbackCause;
      readonly turnLevelCause: FallbackCause | null;
      readonly errorSummary: string;
    }
> {
  const { limits, profile, adapter, runtimeState, tokenBudget } = input;
  const turnKey = `${input.matchId}:${input.turn}:${input.majorPowerId}`;
  const breaker = getProviderCircuitBreaker(runtimeState, profile.providerId);
  const semaphore = getProviderSemaphore(
    runtimeState,
    profile.providerId,
    resolveProviderConcurrency(profile)
  );
  const sleepImplementation = input.sleepFn ?? defaultAbortableSleep;
  const combinedSignal = input.externalSignal
    ? AbortSignal.any([input.externalSignal, input.llmBarrierSignal])
    : input.llmBarrierSignal;
  const estimatedInputTokens = estimateTokensFromText(
    assembled.staticPrefix + assembled.dynamicContext
  );
  const reservationTokens = estimatedInputTokens + maxOutputTokens;

  for (let transportAttempt = 0; transportAttempt <= limits.maxTransportRetries; transportAttempt += 1) {
    if (input.externalSignal?.aborted) {
      return { kind: "aborted" };
    }
    if (input.llmBarrierSignal.aborted) {
      return {
        kind: "fallback",
        cause: "timeout",
        turnLevelCause: "timeout",
        errorSummary: "Turn or stage deadline reached before dispatch."
      };
    }

    const breakerDecision = await breaker.enter(turnKey, combinedSignal);
    if (breakerDecision.kind === "aborted") {
      if (input.externalSignal?.aborted) {
        return { kind: "aborted" };
      }
      return {
        kind: "fallback",
        cause: "timeout",
        turnLevelCause: "timeout",
        errorSummary: "Turn or stage deadline reached while waiting on circuit breaker."
      };
    }
    if (breakerDecision.kind === "short_circuit") {
      return {
        kind: "fallback",
        cause: "outage_short_circuit",
        turnLevelCause: "outage_short_circuit",
        errorSummary: "Provider circuit breaker is open due to consecutive transient failures."
      };
    }

    const isHalfOpenProbe = breakerDecision.kind === "probe";
    const resourceOutcome = await acquirePermitAndTokenReservation(
      semaphore,
      tokenBudget,
      reservationTokens,
      combinedSignal
    );
    if (resourceOutcome.kind === "aborted") {
      if (isHalfOpenProbe) {
        breaker.abandonProbe();
      }
      if (input.externalSignal?.aborted) {
        return { kind: "aborted" };
      }
      return {
        kind: "fallback",
        cause: "timeout",
        turnLevelCause: "timeout",
        errorSummary: "Turn or stage deadline reached while acquiring dispatch resources."
      };
    }
    if (resourceOutcome.kind === "budget_exceeded") {
      if (isHalfOpenProbe) {
        breaker.abandonProbe();
      }
      return {
        kind: "fallback",
        cause: "budget_exceeded",
        turnLevelCause: "budget_exceeded",
        errorSummary: "Turn or round token budget exhausted before dispatch."
      };
    }

    const { releasePermit, lease } = resourceOutcome;
    accumulators.attempts += 1;
    let callResult;
    try {
      callResult = await adapter.invokeStructured({
        correlation: {
          match_id: input.matchId,
          turn_seq: input.turn,
          major_power_id: input.majorPowerId,
          stage_id: input.stageId,
          role_id: input.roleId,
          attempt: accumulators.attempts
        },
        archetype: input.archetype,
        model,
        staticPrefix: assembled.staticPrefix,
        dynamicContext: assembled.dynamicContext,
        schemaName: input.schemaName,
        providerOutputSchema: assembled.providerOutputSchema,
        maxOutputTokens,
        signal: combinedSignal
      });
    } catch {
      lease.releaseUnspent();
      releasePermit();
      if (isHalfOpenProbe) {
        breaker.recordTransientExhausted(true, turnKey, limits.outageConsecutiveFailures);
        return {
          kind: "fallback",
          cause: "provider_transient_exhausted",
          turnLevelCause: "outage_short_circuit",
          errorSummary: "Provider adapter threw an unexpected error during HALF_OPEN probe."
        };
      }
      callResult = {
        ok: false as const,
        error: {
          code: "PROVIDER_TRANSIENT_ERROR" as const,
          message: "Provider adapter threw an unexpected runtime exception.",
          retryable: true
        }
      };
    }

    if (callResult.ok) {
      const response = callResult.value;
      const actualInputTokens =
        response.usage.inputTokens > 0 ? response.usage.inputTokens : estimatedInputTokens;
      const actualOutputTokens =
        response.usage.outputTokens > 0
          ? response.usage.outputTokens
          : estimateTokensFromText(response.rawText);
      lease.reconcile(actualInputTokens + actualOutputTokens);
      releasePermit();
      breaker.recordHttpReachable(isHalfOpenProbe);

      accumulators.inputTokens += actualInputTokens;
      accumulators.outputTokens += actualOutputTokens;
      accumulators.cachedInputTokens += Math.max(0, response.usage.cachedInputTokens);
      accumulators.latencyMs += Math.max(0, response.latencyMs);
      return { kind: "response", response };
    }

    // Release both token reservation and semaphore permit immediately before classification or backoff.
    lease.releaseUnspent();
    releasePermit();

    const error = callResult.error;
    if (error.code === "ABORTED" || input.externalSignal?.aborted) {
      if (isHalfOpenProbe) {
        breaker.abandonProbe();
      }
      if (input.externalSignal?.aborted) {
        return { kind: "aborted" };
      }
      return {
        kind: "fallback",
        cause: "timeout",
        turnLevelCause: "timeout",
        errorSummary: "LLM call aborted by turn or stage deadline."
      };
    }

    if (error.code === "PROVIDER_REFUSAL") {
      breaker.recordHttpReachable(isHalfOpenProbe);
      return {
        kind: "fallback",
        cause: "provider_refusal",
        turnLevelCause: null,
        errorSummary: error.message
      };
    }

    if (error.code === "PROVIDER_TERMINAL_ERROR" || !error.retryable) {
      if (error.code === "PROVIDER_TERMINAL_ERROR") {
        breaker.recordHttpReachable(isHalfOpenProbe);
      } else if (isHalfOpenProbe) {
        breaker.abandonProbe();
      }
      return {
        kind: "fallback",
        cause: "provider_terminal_error",
        turnLevelCause: "provider_terminal_error",
        errorSummary: error.message
      };
    }

    // Transient retryable failure: HALF_OPEN probes always run with 0 transport retries.
    if (isHalfOpenProbe) {
      breaker.recordTransientExhausted(true, turnKey, limits.outageConsecutiveFailures);
      return {
        kind: "fallback",
        cause: "provider_transient_exhausted",
        turnLevelCause: "outage_short_circuit",
        errorSummary: error.message
      };
    }

    if (transportAttempt < limits.maxTransportRetries) {
      accumulators.transportRetries += 1;
      const delayMs = computeTransportBackoffMs(
        transportAttempt,
        error.retryAfterMs,
        limits.retryAfterCapMs,
        input.jitterFn
      );
      try {
        await sleepImplementation(delayMs, combinedSignal);
      } catch {
        if (input.externalSignal?.aborted) {
          return { kind: "aborted" };
        }
        return {
          kind: "fallback",
          cause: "timeout",
          turnLevelCause: "timeout",
          errorSummary: "Turn or stage deadline elapsed during retry backoff."
        };
      }
      continue;
    }

    const { trippedOpen } = breaker.recordTransientExhausted(
      false,
      turnKey,
      limits.outageConsecutiveFailures
    );
    return {
      kind: "fallback",
      cause: "provider_transient_exhausted",
      turnLevelCause: trippedOpen ? "outage_short_circuit" : null,
      errorSummary: error.message
    };
  }

  return {
    kind: "fallback",
    cause: "provider_transient_exhausted",
    turnLevelCause: null,
    errorSummary: "Transport retries exhausted."
  };
}

/**
 * Executes one role seat through bounded semantic retries, transport retries,
 * circuit-breaker coordination, token budgeting, and cumulative telemetry emission.
 *
 * @param input - Seat configuration, prompt builder, output validator, and runtime handles.
 * @returns Structured `SeatExecutionOutcome` capturing parsed output, fallback cause, abort, or fatal error.
 */
export async function executeRoleSeat<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>
): Promise<SeatExecutionOutcome<Parsed>> {
  const model = resolveSeatModel(input.profile, input.archetype);
  const maxOutputTokens = resolveSeatMaxOutputTokens(input.profile, input.archetype);
  const zeroDigest = "0".repeat(64);
  const accumulators: SeatAccumulators = {
    attempts: 0,
    transportRetries: 0,
    inputTokens: 0,
    outputTokens: 0,
    cachedInputTokens: 0,
    latencyMs: 0,
    schemaHash: zeroDigest,
    promptStaticHash: zeroDigest
  };
  const recordBase = {
    matchId: input.matchId,
    turn: input.turn,
    majorPowerId: input.majorPowerId,
    stageId: input.stageId,
    roleId: input.roleId,
    archetype: input.archetype,
    providerId: input.profile.providerId,
    model,
    scrubContext: input.scrubContext,
    onTelemetry: input.onTelemetry
  };

  let retryFeedback: RetryErrorFeedback | null = null;
  for (let semanticAttempt = 0; semanticAttempt <= input.limits.maxSemanticRetries; semanticAttempt += 1) {
    const assembledResult = input.buildPrompt(retryFeedback);
    if (!assembledResult.ok) {
      if (isCinv2PromptMemoryError(assembledResult.error)) {
        return { kind: "fatal_cinv2", message: assembledResult.error.message };
      }
      const record = buildAndEmitSeatRecord(
        recordBase,
        accumulators,
        "fallback",
        "schema_validation_failed",
        assembledResult.error.message
      );
      return { kind: "fallback", cause: "schema_validation_failed", turnLevelCause: null, record };
    }

    const assembled = assembledResult.value;
    if (accumulators.schemaHash === zeroDigest) {
      const schemaHashResult = computeSha256Hex(JSON.stringify(assembled.outputSchema));
      const prefixHashResult = computeSha256Hex(assembled.staticPrefix);
      accumulators.schemaHash = schemaHashResult.ok ? schemaHashResult.value : zeroDigest;
      accumulators.promptStaticHash = prefixHashResult.ok ? prefixHashResult.value : zeroDigest;
    }

    const transportOutcome = await invokeWithTransportRetries(
      input,
      assembled,
      model,
      maxOutputTokens,
      accumulators
    );
    if (transportOutcome.kind === "aborted") {
      return { kind: "aborted" };
    }
    if (transportOutcome.kind === "fallback") {
      const record = buildAndEmitSeatRecord(
        recordBase,
        accumulators,
        "fallback",
        transportOutcome.cause,
        transportOutcome.errorSummary
      );
      return {
        kind: "fallback",
        cause: transportOutcome.cause,
        turnLevelCause: transportOutcome.turnLevelCause,
        record
      };
    }

    const validation = await input.validateOutput(
      transportOutcome.response.rawText,
      transportOutcome.response.finishReason
    );
    if (validation.kind === "valid") {
      const record = buildAndEmitSeatRecord(
        recordBase,
        accumulators,
        "succeeded",
        null,
        null
      );
      return { kind: "succeeded", parsed: validation.parsed, record };
    }
    if (validation.kind === "fatal_cinv2") {
      return { kind: "fatal_cinv2", message: validation.message };
    }
    if (validation.kind === "fatal_engine") {
      return { kind: "fatal_engine", error: validation.error };
    }
    if (validation.kind === "victory") {
      return { kind: "victory" };
    }

    if (semanticAttempt < input.limits.maxSemanticRetries) {
      const nextErrors: RetryErrorItem[] = [...validation.feedbackItems];
      // REV-037: attach a typed concise-output hint on length truncation without reflecting prose.
      if (transportOutcome.response.finishReason === "length") {
        nextErrors.push({
          code: "SCHEMA_VALIDATION_FAILED",
          path: "$",
          summary:
            "Previous response hit maxOutputTokens truncation; emit concise valid JSON within the output token ceiling."
        });
      }
      retryFeedback = {
        side_id: input.sideId,
        major_power_id: input.majorPowerId,
        role_id: input.roleId,
        turn: input.turn,
        phase: input.phase,
        theater_command_id: input.theaterCommandId,
        errors: nextErrors
      };
      continue;
    }

    const finalCause: FallbackCause =
      validation.cause === "stage3_subtree_invalid" || validation.cause === "stage2_action_illegal"
        ? validation.cause
        : input.limits.maxSemanticRetries === 0
          ? "schema_validation_failed"
          : "semantic_retry_exhausted";
    const record = buildAndEmitSeatRecord(
      recordBase,
      accumulators,
      "fallback",
      finalCause,
      validation.errorSummary
    );
    return { kind: "fallback", cause: finalCause, turnLevelCause: null, record };
  }

  const record = buildAndEmitSeatRecord(
    recordBase,
    accumulators,
    "fallback",
    "semantic_retry_exhausted",
    "Semantic retries exhausted."
  );
  return { kind: "fallback", cause: "semantic_retry_exhausted", turnLevelCause: null, record };
}
