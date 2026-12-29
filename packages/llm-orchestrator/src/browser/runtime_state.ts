/**
 * Match-scoped `ProviderRuntimeState` owning per-provider abort-aware concurrency
 * semaphores, 3-state single-flight `HALF_OPEN` circuit breakers with FIFO waiter
 * promotion, and atomic dual-ceiling (`power` + `round`) token budget reservation
 * (`design.md` §2.3.2; covers `G-2`, `INV-7`).
 */

import { errorResult, okResult } from "./shared_helpers.js";
import type { OrchestratorResult, ProviderRuntimeState } from "./types.js";

/** Outcome returned when entering a provider's 3-state circuit breaker before dispatch. */
export type CircuitBreakerEntry =
  | { readonly kind: "proceed" }
  | { readonly kind: "probe" }
  | { readonly kind: "short_circuit" }
  | { readonly kind: "aborted" };

/** Generic FIFO queue waiter supporting one-shot `AbortSignal` cancellation and cleanup. */
interface AbortableQueueWaiter<Value> {
  readonly resolve: (value: Value) => void;
  readonly cleanupAbort: () => void;
  settled: boolean;
}

/** Enqueues one abort-aware waiter onto `queue`, resolving via `createAbortedValue` if canceled. */
function enqueueAbortableWaiter<Value>(
  queue: AbortableQueueWaiter<Value>[],
  signal: AbortSignal,
  createAbortedValue: () => Value
): Promise<Value> {
  return new Promise((resolve) => {
    const waiter: AbortableQueueWaiter<Value> = {
      resolve,
      cleanupAbort: () => {
        signal.removeEventListener("abort", handleAbort);
      },
      settled: false
    };
    const handleAbort = (): void => {
      if (waiter.settled) {
        return;
      }
      waiter.settled = true;
      const waiterIndex = queue.indexOf(waiter);
      if (waiterIndex >= 0) {
        queue.splice(waiterIndex, 1);
      }
      waiter.cleanupAbort();
      resolve(createAbortedValue());
    };
    signal.addEventListener("abort", handleAbort, { once: true });
    queue.push(waiter);
  });
}

/** Shifts and settles the next non-aborted FIFO waiter from `queue`, or returns `null`. */
function shiftNextLiveWaiter<Value>(
  queue: AbortableQueueWaiter<Value>[]
): AbortableQueueWaiter<Value> | null {
  while (queue.length > 0) {
    const nextWaiter = queue.shift()!;
    if (nextWaiter.settled) {
      continue;
    }
    nextWaiter.settled = true;
    nextWaiter.cleanupAbort();
    return nextWaiter;
  }
  return null;
}

/**
 * Abort-aware FIFO concurrency semaphore bounding concurrent outbound calls per provider.
 *
 * Callers acquire permits with an `AbortSignal`; canceled waiters are removed immediately
 * without consuming capacity, and released permits wake waiters in strict FIFO order.
 */
export class AbortableSemaphore {
  private capacity: number;
  private activeCount = 0;
  private readonly waiters: AbortableQueueWaiter<OrchestratorResult<() => void>>[] = [];

  /**
   * Initializes a semaphore with `initialCapacity` permits (clamped to `>= 1`).
   *
   * @param initialCapacity - Maximum concurrent permits allowed for this provider.
   */
  constructor(initialCapacity: number) {
    this.capacity = Math.max(1, initialCapacity);
  }

  /**
   * Updates effective capacity when a subsequent turn configures a tighter or looser cap,
   * waking queued waiters if capacity increased.
   *
   * @param nextCapacity - New maximum concurrent permit count (clamped to `>= 1`).
   */
  setCapacity(nextCapacity: number): void {
    this.capacity = Math.max(1, nextCapacity);
    this.drainWaiters();
  }

  /**
   * Acquires one concurrency permit abort-aware, returning an idempotent `release` callback
   * or `ABORTED` when `signal` fires before a permit is granted.
   *
   * @param signal - Caller abort signal cancelling permit acquisition while queued.
   * @returns `OrchestratorResult` containing an idempotent release callback or `ABORTED`.
   */
  acquire(signal: AbortSignal): Promise<OrchestratorResult<() => void>> {
    if (signal.aborted) {
      return Promise.resolve(
        errorResult("ABORTED", "Semaphore acquisition aborted by caller signal.", false)
      );
    }
    if (this.activeCount < this.capacity) {
      this.activeCount += 1;
      return Promise.resolve(okResult(this.createReleaseCallback()));
    }
    return enqueueAbortableWaiter(this.waiters, signal, () =>
      errorResult("ABORTED", "Semaphore acquisition aborted while waiting.", false)
    );
  }

  /** Creates an idempotent release function waking the next non-aborted waiter. */
  private createReleaseCallback(): () => void {
    let released = false;
    return () => {
      if (released) {
        return;
      }
      released = true;
      this.activeCount = Math.max(0, this.activeCount - 1);
      this.drainWaiters();
    };
  }

  /** Grants freed capacity to queued waiters in strict FIFO order. */
  private drainWaiters(): void {
    while (this.activeCount < this.capacity) {
      const nextWaiter = shiftNextLiveWaiter(this.waiters);
      if (nextWaiter === null) {
        return;
      }
      this.activeCount += 1;
      nextWaiter.resolve(okResult(this.createReleaseCallback()));
    }
  }
}

/**
 * Per-provider 3-state circuit breaker (`CLOSED`, `OPEN`, `HALF_OPEN`) implementing
 * single-flight `HALF_OPEN` probes and FIFO waiter coalescing (`design.md` §2.3.2).
 *
 * Transitions:
 * - `CLOSED` -> `OPEN` after `outageThreshold` consecutive transport-exhausted failures.
 * - `OPEN` -> `HALF_OPEN` when a subsequent turn (`turnKey !== trippedTurnKey`) enters.
 * - `HALF_OPEN` -> `CLOSED` on any HTTP-reachable outcome (`2xx`, refusal, or `4xx` terminal).
 * - `HALF_OPEN` -> `OPEN` on a transport-exhausted failure during the single-flight probe.
 * - Aborted or budget-rejected probes stay `HALF_OPEN` and promote the next FIFO waiter.
 */
export class ProviderCircuitBreaker {
  private status: "CLOSED" | "OPEN" | "HALF_OPEN" = "CLOSED";
  private consecutiveFailures = 0;
  private trippedTurnKey: string | null = null;
  private probeInFlight = false;
  private readonly coalescedWaiters: AbortableQueueWaiter<CircuitBreakerEntry>[] = [];

  /**
   * Enters the circuit breaker before an outbound LLM call, returning `"proceed"`, `"probe"`,
   * `"short_circuit"`, or `"aborted"` while coalescing concurrent callers during `HALF_OPEN`.
   *
   * @param turnKey - Turn-scoped identifier (`matchId:turn:majorPowerId`) gating `OPEN` cooldown.
   * @param signal - Caller abort signal cancelling a coalesced `HALF_OPEN` wait.
   * @returns Promise resolving to the caller's `CircuitBreakerEntry` decision.
   */
  enter(turnKey: string, signal: AbortSignal): Promise<CircuitBreakerEntry> {
    if (signal.aborted) {
      return Promise.resolve({ kind: "aborted" });
    }
    if (this.status === "CLOSED") {
      return Promise.resolve({ kind: "proceed" });
    }
    if (this.status === "OPEN") {
      if (this.trippedTurnKey === turnKey) {
        return Promise.resolve({ kind: "short_circuit" });
      }
      this.status = "HALF_OPEN";
      this.probeInFlight = true;
      return Promise.resolve({ kind: "probe" });
    }

    if (!this.probeInFlight) {
      this.probeInFlight = true;
      return Promise.resolve({ kind: "probe" });
    }
    return enqueueAbortableWaiter(this.coalescedWaiters, signal, () => ({ kind: "aborted" }));
  }

  /**
   * Records an HTTP-reachable outcome (`2xx`, refusal, or `4xx` terminal error), resetting
   * consecutive transient failure counts and closing any active `HALF_OPEN` probe.
   *
   * Ignores stale non-probe completions arriving while the breaker is already `OPEN` so
   * concurrent in-flight requests cannot clear `trippedTurnKey` mid-cooldown.
   *
   * @param wasProbe - Whether the completing call owned the single-flight `HALF_OPEN` probe.
   */
  recordHttpReachable(wasProbe: boolean): void {
    if (this.status === "OPEN" && !wasProbe) {
      return;
    }
    this.consecutiveFailures = 0;
    this.trippedTurnKey = null;
    if (wasProbe || this.status === "HALF_OPEN") {
      this.status = "CLOSED";
      this.probeInFlight = false;
      this.settleAllWaiters({ kind: "proceed" });
    }
  }

  /**
   * Records a transport-exhausted transient failure, immediately reopening `OPEN` on a failed
   * `HALF_OPEN` probe or tripping `OPEN` once `consecutiveFailures >= outageThreshold`.
   *
   * @param wasProbe - Whether the failing call owned the single-flight `HALF_OPEN` probe.
   * @param turnKey - Current turn key stamped onto the `OPEN` state.
   * @param outageThreshold - Consecutive failure ceiling required to trip `OPEN`.
   * @returns Object reporting whether this call tripped or reopened `OPEN`.
   */
  recordTransientExhausted(
    wasProbe: boolean,
    turnKey: string,
    outageThreshold: number
  ): { readonly trippedOpen: boolean } {
    if (wasProbe) {
      this.status = "OPEN";
      this.trippedTurnKey = turnKey;
      this.probeInFlight = false;
      this.settleAllWaiters({ kind: "short_circuit" });
      return { trippedOpen: true };
    }
    this.consecutiveFailures += 1;
    if (this.consecutiveFailures >= outageThreshold) {
      this.status = "OPEN";
      this.trippedTurnKey = turnKey;
      this.probeInFlight = false;
      this.settleAllWaiters({ kind: "short_circuit" });
      return { trippedOpen: true };
    }
    return { trippedOpen: false };
  }

  /**
   * Releases an aborted or budget-rejected `HALF_OPEN` probe without re-tripping `OPEN`,
   * promoting the next non-aborted FIFO waiter to become the new single-flight probe.
   */
  abandonProbe(): void {
    if (this.status !== "HALF_OPEN") {
      return;
    }
    this.probeInFlight = false;
    const nextWaiter = shiftNextLiveWaiter(this.coalescedWaiters);
    if (nextWaiter !== null) {
      this.probeInFlight = true;
      nextWaiter.resolve({ kind: "probe" });
    }
  }

  /** Resolves all pending coalesced waiters with `decision`. */
  private settleAllWaiters(decision: CircuitBreakerEntry): void {
    while (true) {
      const nextWaiter = shiftNextLiveWaiter(this.coalescedWaiters);
      if (nextWaiter === null) {
        return;
      }
      nextWaiter.resolve(decision);
    }
  }
}

/** Internal state container backing the opaque `ProviderRuntimeState` handle. */
export interface InternalProviderRuntimeState extends ProviderRuntimeState {
  readonly semaphores: Map<string, AbortableSemaphore>;
  readonly breakers: Map<string, ProviderCircuitBreaker>;
}

/** Registry linking opaque `ProviderRuntimeState` objects to internal mutable state. */
const RUNTIME_STATE_REGISTRY = new WeakMap<ProviderRuntimeState, InternalProviderRuntimeState>();

/**
 * Creates a match-scoped `ProviderRuntimeState` handle owning per-provider concurrency
 * semaphores and 3-state circuit breakers across sequential turns.
 *
 * @returns Opaque `ProviderRuntimeState` handle safe to pass into `runMajorPowerTurn` or `runMatchLoop`.
 */
export function createProviderRuntimeState(): ProviderRuntimeState {
  const internalState: InternalProviderRuntimeState = {
    brand: "ProviderRuntimeState",
    semaphores: new Map<string, AbortableSemaphore>(),
    breakers: new Map<string, ProviderCircuitBreaker>()
  };
  const publicHandle: ProviderRuntimeState = { brand: "ProviderRuntimeState" };
  RUNTIME_STATE_REGISTRY.set(publicHandle, internalState);
  return publicHandle;
}

/**
 * Resolves the internal runtime state backing `handle`, or creates a fresh isolated instance
 * when `handle` is omitted or unrecognized.
 *
 * @param handle - Optional public `ProviderRuntimeState` handle supplied by a caller.
 * @returns Backing `InternalProviderRuntimeState` container.
 */
export function resolveInternalProviderRuntimeState(
  handle?: ProviderRuntimeState
): InternalProviderRuntimeState {
  if (handle !== undefined) {
    const registered = RUNTIME_STATE_REGISTRY.get(handle);
    if (registered !== undefined) {
      return registered;
    }
  }
  const fallbackHandle = createProviderRuntimeState();
  return RUNTIME_STATE_REGISTRY.get(fallbackHandle)!;
}

/**
 * Returns or initializes the per-provider `AbortableSemaphore`, updating its capacity
 * to `effectiveConcurrency`.
 *
 * @param state - Match-scoped internal provider runtime state.
 * @param providerId - Configured provider profile identifier.
 * @param effectiveConcurrency - Effective concurrency limit (`>= 1`).
 * @returns Provider's `AbortableSemaphore`.
 */
export function getProviderSemaphore(
  state: InternalProviderRuntimeState,
  providerId: string,
  effectiveConcurrency: number
): AbortableSemaphore {
  const existing = state.semaphores.get(providerId);
  if (existing !== undefined) {
    existing.setCapacity(effectiveConcurrency);
    return existing;
  }
  const created = new AbortableSemaphore(effectiveConcurrency);
  state.semaphores.set(providerId, created);
  return created;
}

/**
 * Returns or initializes the per-provider 3-state `ProviderCircuitBreaker`.
 *
 * @param state - Match-scoped internal provider runtime state.
 * @param providerId - Configured provider profile identifier.
 * @returns Provider's `ProviderCircuitBreaker`.
 */
export function getProviderCircuitBreaker(
  state: InternalProviderRuntimeState,
  providerId: string
): ProviderCircuitBreaker {
  const existing = state.breakers.get(providerId);
  if (existing !== undefined) {
    return existing;
  }
  const created = new ProviderCircuitBreaker();
  state.breakers.set(providerId, created);
  return created;
}

/** Lease representing an atomic pre-call token reservation against turn and round ceilings. */
export interface TokenReservationLease {
  /** Reconciles the reservation with actual completed input+output token usage. */
  reconcile(actualTotalTokens: number): void;
  /** Releases the full pre-call reservation when an attempt fails or aborts before completion. */
  releaseUnspent(): void;
}

/** Outcome of attempting an immediate atomic token reservation. */
export type TokenReservationAttempt =
  | { readonly kind: "reserved"; readonly lease: TokenReservationLease }
  | { readonly kind: "wait_for_reconcile" }
  | { readonly kind: "exceeded" };

/**
 * Atomic dual-ceiling (`powerTokenBudget` and `roundRemainingTokens`) token tracker
 * implementing wait-for-reconcile before failing with `BUDGET_EXCEEDED` (`design.md` §2.3.2).
 */
export class TurnTokenBudgetTracker {
  private readonly powerLimit: number;
  private readonly roundLimit: number;
  private actualSpent = 0;
  private inFlightReserved = 0;
  private readonly reconcileWaiters: Set<() => void> = new Set();

  /**
   * Initializes a turn token tracker enforcing `powerLimit` and `roundLimit` independently.
   *
   * @param powerLimit - Maximum combined input+output tokens for the active major power turn.
   * @param roundLimit - Remaining combined input+output tokens available for the campaign round.
   */
  constructor(powerLimit: number, roundLimit: number) {
    this.powerLimit = Math.max(0, powerLimit);
    this.roundLimit = Math.max(0, roundLimit);
  }

  /**
   * Attempts to reserve `reservationTokens` atomically against both remaining ceilings.
   *
   * Returns `"reserved"` with a lease when both ceilings fit immediately, `"wait_for_reconcile"`
   * when in-flight reservations could release enough room upon reconciliation, or `"exceeded"`
   * when neither ceiling can accommodate `reservationTokens`.
   *
   * @param reservationTokens - Worst-case input+output tokens reserved prior to dispatch.
   * @returns Discriminated `TokenReservationAttempt` decision.
   */
  tryReserve(reservationTokens: number): TokenReservationAttempt {
    const required = Math.max(0, reservationTokens);
    const powerRemaining = Math.max(0, this.powerLimit - this.actualSpent - this.inFlightReserved);
    const roundRemaining = Math.max(0, this.roundLimit - this.actualSpent - this.inFlightReserved);

    if (powerRemaining >= required && roundRemaining >= required) {
      this.inFlightReserved += required;
      return { kind: "reserved", lease: this.createLease(required) };
    }

    const canPotentiallyFit =
      this.inFlightReserved > 0 &&
      this.actualSpent + required <= this.powerLimit &&
      this.actualSpent + required <= this.roundLimit;
    if (canPotentiallyFit) {
      return { kind: "wait_for_reconcile" };
    }

    return { kind: "exceeded" };
  }

  /**
   * Waits abort-aware until any in-flight token reservation reconciles or releases.
   *
   * @param signal - Caller abort signal returning `ABORTED` if triggered while parked.
   * @returns `OrchestratorResult<void>` resolving once reconciliation occurs or `ABORTED`.
   */
  waitForReconcile(signal: AbortSignal): Promise<OrchestratorResult<void>> {
    if (signal.aborted) {
      return Promise.resolve(errorResult("ABORTED", "Token wait aborted by signal.", false));
    }
    if (this.inFlightReserved === 0) {
      return Promise.resolve(okResult(undefined));
    }
    return new Promise((resolve) => {
      let settled = false;
      const onReconcile = (): void => {
        if (settled) {
          return;
        }
        settled = true;
        signal.removeEventListener("abort", onAbort);
        this.reconcileWaiters.delete(onReconcile);
        resolve(okResult(undefined));
      };
      const onAbort = (): void => {
        if (settled) {
          return;
        }
        settled = true;
        this.reconcileWaiters.delete(onReconcile);
        resolve(errorResult("ABORTED", "Token wait aborted by signal.", false));
      };
      this.reconcileWaiters.add(onReconcile);
      signal.addEventListener("abort", onAbort, { once: true });
    });
  }

  /** Creates an idempotent reservation lease notifying parked waiters on settlement. */
  private createLease(reservedAmount: number): TokenReservationLease {
    let settled = false;
    return {
      reconcile: (actualTotalTokens: number) => {
        if (settled) {
          return;
        }
        settled = true;
        this.inFlightReserved = Math.max(0, this.inFlightReserved - reservedAmount);
        this.actualSpent += Math.max(0, Math.floor(actualTotalTokens));
        this.notifyWaiters();
      },
      releaseUnspent: () => {
        if (settled) {
          return;
        }
        settled = true;
        this.inFlightReserved = Math.max(0, this.inFlightReserved - reservedAmount);
        this.notifyWaiters();
      }
    };
  }

  /** Wakes all waiters waiting for an in-flight token reconciliation. */
  private notifyWaiters(): void {
    const snapshot = [...this.reconcileWaiters];
    this.reconcileWaiters.clear();
    for (const wake of snapshot) {
      wake();
    }
  }
}
