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
  resolveProviderConcurrency,
  resolveSeatMaxOutputTokens,
  resolveSeatModel
} from "./coordinator_helpers.js";
import {
  type InternalProviderRuntimeState,
  type ProviderCircuitBreaker,
  type TokenReservationLease,
  TurnTokenBudgetTracker,
  getProviderCircuitBreaker,
  getProviderSemaphore
} from "./runtime_state.js";
import { scrubSecrets } from "./security.js";
import {
  defaultAbortableSleep,
  estimateTokensFromText,
  isCinv2PromptMemoryError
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

/** Mutable counters accumulated across all semantic and transport attempts of one role seat. */
export interface SeatAccumulators {
  attempts: number;
  transportRetries: number;
  inputTokens: number;
  outputTokens: number;
  cachedInputTokens: number;
  latencyMs: number;
  schemaHash: string;
  promptStaticHash: string;
}

/** Shared static seat metadata required to construct a `RoleDispatchRecord`. */
export interface SeatRecordMetadata {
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
}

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
  | {
      readonly kind: "aborted";
      readonly accumulators: SeatAccumulators;
      readonly model: string;
    }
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
  readonly deferSuccessTelemetry?: boolean;
  readonly buildPrompt: (
    retryFeedback: RetryErrorFeedback | null
  ) => PromptMemoryResult<AssembledPrompt>;
  readonly validateOutput: (
    rawText: string,
    finishReason: LlmCallResponse["finishReason"]
  ) => Promise<SeatOutputValidation<Parsed>>;
}

/** Outcome of one bounded transport retry loop for an assembled prompt. */
type TransportLoopOutcome =
  | { readonly kind: "response"; readonly response: LlmCallResponse }
  | { readonly kind: "aborted" }
  | {
      readonly kind: "fallback";
      readonly cause: FallbackCause;
      readonly turnLevelCause: FallbackCause | null;
      readonly errorSummary: string;
    };

/** Outcome of one single transport dispatch attempt inside the retry loop. */
type SingleTransportAttemptOutcome =
  | { readonly kind: "response"; readonly response: LlmCallResponse }
  | { readonly kind: "aborted" }
  | {
      readonly kind: "fallback";
      readonly cause: FallbackCause;
      readonly turnLevelCause: FallbackCause | null;
      readonly errorSummary: string;
    }
  | {
      readonly kind: "error";
      readonly error: OrchestratorError;
      readonly isHalfOpenProbe: boolean;
    };

/** Zero SHA-256 digest used for bypassed seats that never assembled a prompt. */
const ZERO_DIGEST = "0".repeat(64);

/**
 * Invokes an optional telemetry observer inside `try/catch` so observer exceptions can
 * never abort an in-progress turn or bypass transport poisoning rules.
 *
 * @param onTelemetry - Optional caller telemetry observer callback.
 * @param record - Completed cumulative `RoleDispatchRecord` to observe.
 */
export function emitTelemetrySafely(
  onTelemetry: ((record: RoleDispatchRecord) => void) | undefined,
  record: RoleDispatchRecord
): void {
  if (onTelemetry === undefined) {
    return;
  }
  try {
    onTelemetry(record);
  } catch {
    // Observer failures are isolated so telemetry listeners cannot corrupt turn execution.
  }
}

/**
 * Builds one cumulative `RoleDispatchRecord` without emitting it to `onTelemetry`.
 *
 * @param input - Static seat correlation, provider, model, and scrub metadata.
 * @param accumulators - Attempt, retry, token, latency, and digest counters for the seat.
 * @param status - Final seat disposition (`"succeeded"` or `"fallback"`).
 * @param fallbackCause - Fallback cause when `status === "fallback"`, or `null`.
 * @param rawErrorSummary - Optional error diagnostic string scrubbed before storage.
 * @returns Immutable `RoleDispatchRecord`.
 */
export function buildSeatRecord(
  input: SeatRecordMetadata,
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
  return {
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
}

/**
 * Builds one cumulative `RoleDispatchRecord` and emits it safely to `input.onTelemetry`.
 *
 * @param input - Static seat correlation, provider, model, scrub, and observer metadata.
 * @param accumulators - Attempt, retry, token, latency, and digest counters for the seat.
 * @param status - Final seat disposition (`"succeeded"` or `"fallback"`).
 * @param fallbackCause - Fallback cause when `status === "fallback"`, or `null`.
 * @param rawErrorSummary - Optional error diagnostic string scrubbed before storage.
 * @returns Immutable `RoleDispatchRecord`.
 */
export function buildAndEmitSeatRecord(
  input: SeatRecordMetadata,
  accumulators: SeatAccumulators,
  status: "succeeded" | "fallback",
  fallbackCause: FallbackCause | null,
  rawErrorSummary: string | null
): RoleDispatchRecord {
  const record = buildSeatRecord(input, accumulators, status, fallbackCause, rawErrorSummary);
  emitTelemetrySafely(input.onTelemetry, record);
  return record;
}

/**
 * Builds and emits a zero-attempt fallback `RoleDispatchRecord` for bypassed or
 * `fallback_only_mode` seats.
 *
 * @param input - Seat correlation, provider, model, fallback cause, summary, and observer metadata.
 * @returns Zero-attempt fallback `RoleDispatchRecord`.
 */
export function emitBypassedSeatRecord(
  input: SeatRecordMetadata & {
    readonly cause: FallbackCause;
    readonly errorSummary: string;
  }
): RoleDispatchRecord {
  return buildAndEmitSeatRecord(
    input,
    {
      attempts: 0,
      transportRetries: 0,
      inputTokens: 0,
      outputTokens: 0,
      cachedInputTokens: 0,
      latencyMs: 0,
      schemaHash: ZERO_DIGEST,
      promptStaticHash: ZERO_DIGEST
    },
    "fallback",
    input.cause,
    input.errorSummary
  );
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

/** Classifies an aborted wait or call into external `"aborted"` vs internal `"timeout"` fallback. */
function classifyAbortOrTimeout(
  externalSignal: AbortSignal | undefined,
  timeoutErrorSummary: string
):
  | { readonly kind: "aborted" }
  | {
      readonly kind: "fallback";
      readonly cause: "timeout";
      readonly turnLevelCause: "timeout";
      readonly errorSummary: string;
    } {
  return externalSignal?.aborted
    ? { kind: "aborted" }
    : {
        kind: "fallback",
        cause: "timeout",
        turnLevelCause: "timeout",
        errorSummary: timeoutErrorSummary
      };
}

/** Acquires circuit-breaker admission, semaphore permit, and atomic token reservation. */
async function acquireBreakerAndDispatchResources<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  breaker: ProviderCircuitBreaker,
  semaphore: ReturnType<typeof getProviderSemaphore>,
  combinedSignal: AbortSignal,
  turnKey: string,
  reservationTokens: number
): Promise<
  | {
      readonly kind: "ready";
      readonly isHalfOpenProbe: boolean;
      readonly releasePermit: () => void;
      readonly lease: TokenReservationLease;
    }
  | { readonly kind: "aborted" }
  | {
      readonly kind: "fallback";
      readonly cause: FallbackCause;
      readonly turnLevelCause: FallbackCause | null;
      readonly errorSummary: string;
    }
> {
  const breakerDecision = await breaker.enter(turnKey, combinedSignal);
  if (breakerDecision.kind === "aborted") {
    return classifyAbortOrTimeout(
      input.externalSignal,
      "Turn or stage deadline reached while waiting on circuit breaker."
    );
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
    input.tokenBudget,
    reservationTokens,
    combinedSignal
  );
  if (resourceOutcome.kind === "aborted") {
    if (isHalfOpenProbe) {
      breaker.abandonProbe();
    }
    return classifyAbortOrTimeout(
      input.externalSignal,
      "Turn or stage deadline reached while acquiring dispatch resources."
    );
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

  return {
    kind: "ready",
    isHalfOpenProbe,
    releasePermit: resourceOutcome.releasePermit,
    lease: resourceOutcome.lease
  };
}

/** Classifies an uncaught provider adapter exception after releasing dispatch resources. */
function classifyAdapterThrow<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  breaker: ProviderCircuitBreaker,
  isHalfOpenProbe: boolean,
  turnKey: string
): SingleTransportAttemptOutcome {
  if (input.externalSignal?.aborted) {
    if (isHalfOpenProbe) {
      breaker.abandonProbe();
    }
    return { kind: "aborted" };
  }
  if (input.llmBarrierSignal.aborted) {
    if (isHalfOpenProbe) {
      breaker.abandonProbe();
    }
    return {
      kind: "fallback",
      cause: "timeout",
      turnLevelCause: "timeout",
      errorSummary: "LLM call aborted by turn or stage deadline."
    };
  }
  if (isHalfOpenProbe) {
    breaker.recordTransientExhausted(true, turnKey, input.limits.outageConsecutiveFailures);
    return {
      kind: "fallback",
      cause: "provider_transient_exhausted",
      turnLevelCause: "outage_short_circuit",
      errorSummary: "Provider adapter threw an unexpected error during HALF_OPEN probe."
    };
  }
  return {
    kind: "error",
    isHalfOpenProbe: false,
    error: {
      code: "PROVIDER_TRANSIENT_ERROR",
      message: "Provider adapter threw an unexpected runtime exception.",
      retryable: true
    }
  };
}

/** Reconciles token usage, breaker state, and cumulative telemetry counters on a 2xx response. */
function reconcileSuccessfulAttempt(
  response: LlmCallResponse,
  estimatedInputTokens: number,
  lease: TokenReservationLease,
  releasePermit: () => void,
  breaker: ProviderCircuitBreaker,
  isHalfOpenProbe: boolean,
  accumulators: SeatAccumulators
): SingleTransportAttemptOutcome {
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

/** Executes one circuit-breaker-gated, resource-leased single attempt against `adapter`. */
async function runTransportAttempt<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  assembled: AssembledPrompt,
  model: string,
  maxOutputTokens: number,
  accumulators: SeatAccumulators,
  breaker: ProviderCircuitBreaker,
  semaphore: ReturnType<typeof getProviderSemaphore>,
  combinedSignal: AbortSignal,
  turnKey: string,
  estimatedInputTokens: number
): Promise<SingleTransportAttemptOutcome> {
  const admission = await acquireBreakerAndDispatchResources(
    input,
    breaker,
    semaphore,
    combinedSignal,
    turnKey,
    estimatedInputTokens + maxOutputTokens
  );
  if (admission.kind !== "ready") {
    return admission;
  }

  const { isHalfOpenProbe, releasePermit, lease } = admission;
  accumulators.attempts += 1;
  let callResult;
  try {
    callResult = await input.adapter.invokeStructured({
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
    return classifyAdapterThrow(input, breaker, isHalfOpenProbe, turnKey);
  }

  if (callResult.ok) {
    return reconcileSuccessfulAttempt(
      callResult.value,
      estimatedInputTokens,
      lease,
      releasePermit,
      breaker,
      isHalfOpenProbe,
      accumulators
    );
  }

  lease.releaseUnspent();
  releasePermit();
  return { kind: "error", error: callResult.error, isHalfOpenProbe };
}

/** Sleeps for bounded retry backoff while honoring external cancellation and turn deadlines. */
async function sleepBeforeTransportRetry<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  transportAttempt: number,
  retryAfterMs: number | undefined,
  combinedSignal: AbortSignal
): Promise<{ readonly kind: "retry" } | TransportLoopOutcome> {
  const delayMs = computeTransportBackoffMs(
    transportAttempt,
    retryAfterMs,
    input.limits.retryAfterCapMs,
    input.jitterFn
  );
  const sleepImplementation = input.sleepFn ?? defaultAbortableSleep;
  try {
    await sleepImplementation(delayMs, combinedSignal);
  } catch {
    return classifyAbortOrTimeout(
      input.externalSignal,
      "Turn or stage deadline elapsed during retry backoff."
    );
  }
  return { kind: "retry" };
}

/** Classifies a non-ok transport attempt, updating breaker state and sleeping before retry when eligible. */
async function handleTransportFailure<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  error: OrchestratorError,
  isHalfOpenProbe: boolean,
  transportAttempt: number,
  accumulators: SeatAccumulators,
  breaker: ProviderCircuitBreaker,
  combinedSignal: AbortSignal,
  turnKey: string
): Promise<{ readonly kind: "retry" } | TransportLoopOutcome> {
  if (error.code === "ABORTED" || input.externalSignal?.aborted) {
    if (isHalfOpenProbe) {
      breaker.abandonProbe();
    }
    return classifyAbortOrTimeout(
      input.externalSignal,
      "LLM call aborted by turn or stage deadline."
    );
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
  if (isHalfOpenProbe) {
    breaker.recordTransientExhausted(true, turnKey, input.limits.outageConsecutiveFailures);
    return {
      kind: "fallback",
      cause: "provider_transient_exhausted",
      turnLevelCause: "outage_short_circuit",
      errorSummary: error.message
    };
  }

  if (transportAttempt < input.limits.maxTransportRetries) {
    accumulators.transportRetries += 1;
    return await sleepBeforeTransportRetry(input, transportAttempt, error.retryAfterMs, combinedSignal);
  }

  const { trippedOpen } = breaker.recordTransientExhausted(
    false,
    turnKey,
    input.limits.outageConsecutiveFailures
  );
  return {
    kind: "fallback",
    cause: "provider_transient_exhausted",
    turnLevelCause: trippedOpen ? "outage_short_circuit" : null,
    errorSummary: error.message
  };
}

/** Executes the bounded transport retry loop for one assembled prompt. */
async function invokeWithTransportRetries<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  assembled: AssembledPrompt,
  model: string,
  maxOutputTokens: number,
  accumulators: SeatAccumulators
): Promise<TransportLoopOutcome> {
  const turnKey = `${input.matchId}:${input.turn}:${input.majorPowerId}`;
  const breaker = getProviderCircuitBreaker(input.runtimeState, input.profile.providerId);
  const semaphore = getProviderSemaphore(
    input.runtimeState,
    input.profile.providerId,
    resolveProviderConcurrency(input.profile)
  );
  const combinedSignal = input.externalSignal
    ? AbortSignal.any([input.externalSignal, input.llmBarrierSignal])
    : input.llmBarrierSignal;
  const estimatedInputTokens = estimateTokensFromText(
    assembled.staticPrefix + assembled.dynamicContext
  );

  for (
    let transportAttempt = 0;
    transportAttempt <= input.limits.maxTransportRetries;
    transportAttempt += 1
  ) {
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

    const attemptOutcome = await runTransportAttempt(
      input,
      assembled,
      model,
      maxOutputTokens,
      accumulators,
      breaker,
      semaphore,
      combinedSignal,
      turnKey,
      estimatedInputTokens
    );
    if (attemptOutcome.kind !== "error") {
      return attemptOutcome;
    }

    const failureDecision = await handleTransportFailure(
      input,
      attemptOutcome.error,
      attemptOutcome.isHalfOpenProbe,
      transportAttempt,
      accumulators,
      breaker,
      combinedSignal,
      turnKey
    );
    if (failureDecision.kind !== "retry") {
      return failureDecision;
    }
  }

  return {
    kind: "fallback",
    cause: "provider_transient_exhausted",
    turnLevelCause: null,
    errorSummary: "Transport retries exhausted."
  };
}

/** Builds typed non-reflecting `RetryErrorFeedback` for the next semantic retry attempt (`REV-037`). */
function buildSemanticRetryFeedback<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  feedbackItems: readonly RetryErrorItem[],
  finishReason: LlmCallResponse["finishReason"]
): RetryErrorFeedback {
  const nextErrors: RetryErrorItem[] = [...feedbackItems];
  if (finishReason === "length") {
    nextErrors.push({
      code: "SCHEMA_VALIDATION_FAILED",
      path: "$",
      summary:
        "Previous response hit maxOutputTokens truncation; emit concise valid JSON within the output token ceiling."
    });
  }
  return {
    side_id: input.sideId,
    major_power_id: input.majorPowerId,
    role_id: input.roleId,
    turn: input.turn,
    phase: input.phase,
    theater_command_id: input.theaterCommandId,
    errors: nextErrors
  };
}

/** Resolves the terminal semantic `FallbackCause` once semantic retries are exhausted. */
function resolveFinalSemanticFallbackCause(
  validationCause: FallbackCause,
  maxSemanticRetries: number
): FallbackCause {
  if (
    validationCause === "stage3_subtree_invalid" ||
    validationCause === "stage2_action_illegal"
  ) {
    return validationCause;
  }
  return maxSemanticRetries === 0 ? "schema_validation_failed" : "semantic_retry_exhausted";
}

/** Outcome of one semantic prompt/transport/validation iteration inside `executeRoleSeat`. */
type SemanticAttemptStep<Parsed> =
  | { readonly kind: "done"; readonly outcome: SeatExecutionOutcome<Parsed> }
  | { readonly kind: "retry"; readonly nextFeedback: RetryErrorFeedback };

/** Translates a `SeatOutputValidation` result into a terminal outcome or next semantic retry step. */
function handleValidatedSeatOutput<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  recordBase: SeatRecordMetadata,
  accumulators: SeatAccumulators,
  validation: SeatOutputValidation<Parsed>,
  finishReason: LlmCallResponse["finishReason"],
  semanticAttempt: number
): SemanticAttemptStep<Parsed> {
  if (validation.kind === "valid") {
    const record = input.deferSuccessTelemetry
      ? buildSeatRecord(recordBase, accumulators, "succeeded", null, null)
      : buildAndEmitSeatRecord(recordBase, accumulators, "succeeded", null, null);
    return { kind: "done", outcome: { kind: "succeeded", parsed: validation.parsed, record } };
  }
  if (validation.kind !== "retryable_semantic") {
    return { kind: "done", outcome: validation };
  }
  if (semanticAttempt < input.limits.maxSemanticRetries) {
    return {
      kind: "retry",
      nextFeedback: buildSemanticRetryFeedback(input, validation.feedbackItems, finishReason)
    };
  }
  const finalCause = resolveFinalSemanticFallbackCause(
    validation.cause,
    input.limits.maxSemanticRetries
  );
  const record = buildAndEmitSeatRecord(
    recordBase,
    accumulators,
    "fallback",
    finalCause,
    validation.errorSummary
  );
  return {
    kind: "done",
    outcome: { kind: "fallback", cause: finalCause, turnLevelCause: null, record }
  };
}

/** Runs one prompt-assembly, transport, and output-validation semantic attempt. */
async function runSingleSemanticAttempt<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>,
  recordBase: SeatRecordMetadata,
  model: string,
  maxOutputTokens: number,
  accumulators: SeatAccumulators,
  retryFeedback: RetryErrorFeedback | null,
  semanticAttempt: number
): Promise<SemanticAttemptStep<Parsed>> {
  const assembledResult = input.buildPrompt(retryFeedback);
  if (!assembledResult.ok) {
    if (isCinv2PromptMemoryError(assembledResult.error)) {
      return { kind: "done", outcome: { kind: "fatal_cinv2", message: assembledResult.error.message } };
    }
    const record = buildAndEmitSeatRecord(
      recordBase,
      accumulators,
      "fallback",
      "schema_validation_failed",
      assembledResult.error.message
    );
    return {
      kind: "done",
      outcome: { kind: "fallback", cause: "schema_validation_failed", turnLevelCause: null, record }
    };
  }

  const assembled = assembledResult.value;
  if (accumulators.schemaHash === ZERO_DIGEST) {
    const schemaHashResult = computeSha256Hex(JSON.stringify(assembled.outputSchema));
    const prefixHashResult = computeSha256Hex(assembled.staticPrefix);
    accumulators.schemaHash = schemaHashResult.ok ? schemaHashResult.value : ZERO_DIGEST;
    accumulators.promptStaticHash = prefixHashResult.ok ? prefixHashResult.value : ZERO_DIGEST;
  }

  const transportOutcome = await invokeWithTransportRetries(
    input,
    assembled,
    model,
    maxOutputTokens,
    accumulators
  );
  if (transportOutcome.kind === "aborted") {
    return { kind: "done", outcome: { kind: "aborted", accumulators, model } };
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
      kind: "done",
      outcome: {
        kind: "fallback",
        cause: transportOutcome.cause,
        turnLevelCause: transportOutcome.turnLevelCause,
        record
      }
    };
  }

  const validation = await input.validateOutput(
    transportOutcome.response.rawText,
    transportOutcome.response.finishReason
  );
  return handleValidatedSeatOutput(
    input,
    recordBase,
    accumulators,
    validation,
    transportOutcome.response.finishReason,
    semanticAttempt
  );
}

/**
 * Executes one role seat through bounded semantic retries, transport retries,
 * circuit-breaker coordination, token budgeting, and cumulative telemetry emission.
 *
 * Returns accumulated `SeatAccumulators` alongside `{ kind: "aborted" }` so Case 3
 * post-mutation cancellation preserves spent tokens and attempt counts accurately.
 * When `input.deferSuccessTelemetry` is `true`, callers own emitting `"succeeded"`
 * telemetry once downstream action commit-vs-abort disposition settles.
 *
 * @param input - Seat configuration, prompt builder, output validator, and runtime handles.
 * @returns Structured `SeatExecutionOutcome` capturing parsed output, fallback cause, abort, or fatal error.
 */
export async function executeRoleSeat<Parsed>(
  input: ExecuteRoleSeatInput<Parsed>
): Promise<SeatExecutionOutcome<Parsed>> {
  const model = resolveSeatModel(input.profile, input.archetype);
  const maxOutputTokens = resolveSeatMaxOutputTokens(input.profile, input.archetype);
  const accumulators: SeatAccumulators = {
    attempts: 0,
    transportRetries: 0,
    inputTokens: 0,
    outputTokens: 0,
    cachedInputTokens: 0,
    latencyMs: 0,
    schemaHash: ZERO_DIGEST,
    promptStaticHash: ZERO_DIGEST
  };
  const recordBase: SeatRecordMetadata = {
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
  for (
    let semanticAttempt = 0;
    semanticAttempt <= input.limits.maxSemanticRetries;
    semanticAttempt += 1
  ) {
    const attemptResult: SemanticAttemptStep<Parsed> = await runSingleSemanticAttempt(
      input,
      recordBase,
      model,
      maxOutputTokens,
      accumulators,
      retryFeedback,
      semanticAttempt
    );
    if (attemptResult.kind === "done") {
      return attemptResult.outcome;
    }
    retryFeedback = attemptResult.nextFeedback;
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
