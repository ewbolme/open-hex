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

/** Waiter queued on an abort-aware concurrency semaphore. */
interface SemaphoreWaiter {
  readonly resolve: (permit: OrchestratorResult<() => void>) => void;
  readonly cleanupAbort: () => void;
  settled: boolean;
}

/** Abort-aware FIFO concurrency semaphore bounding concurrent calls per provider. */
export class AbortableSemaphore {
  private capacity: number;
  private activeCount = 0;
  private readonly waiters: SemaphoreWaiter[] = [];

  /** Initializes a semaphore with `initialCapacity` permits (`>= 1`). */
  constructor(initialCapacity: number) {
    this.capacity = Math.max(1, initialCapacity);
  }

  /** Updates effective capacity if a later turn configures a tighter or looser cap. */
  setCapacity(nextCapacity: number): void {
    this.capacity = Math.max(1, nextCapacity);
    this.drainWaiters();
  }

  /** Acquires one permit abort-aware, returning an idempotent `release` callback. */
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

    return new Promise((resolve) => {
      const waiter: SemaphoreWaiter = {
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
        const waiterIndex = this.waiters.indexOf(waiter);
        if (waiterIndex >= 0) {
          this.waiters.splice(waiterIndex, 1);
        }
        waiter.cleanupAbort();
        resolve(errorResult("ABORTED", "Semaphore acquisition aborted while waiting.", false));
      };
      signal.addEventListener("abort", handleAbort, { once: true });
      this.waiters.push(waiter);
    });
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
    while (this.activeCount < this.capacity && this.waiters.length > 0) {
      const nextWaiter = this.waiters.shift()!;
      if (nextWaiter.settled) {
        continue;
      }
      nextWaiter.settled = true;
      nextWaiter.cleanupAbort();
      this.activeCount += 1;
      nextWaiter.resolve(okResult(this.createReleaseCallback()));
    }
  }
}

/** Coalesced waiter parked behind an in-flight `HALF_OPEN` circuit breaker probe. */
interface BreakerWaiter {
  readonly resolve: (decision: CircuitBreakerEntry) => void;
  readonly cleanupAbort: () => void;
  settled: boolean;
}

/** Per-provider 3-state circuit breaker (`CLOSED`, `OPEN`, `HALF_OPEN`) with single-flight probes. */
export class ProviderCircuitBreaker {
  private status: "CLOSED" | "OPEN" | "HALF_OPEN" = "CLOSED";
  private consecutiveFailures = 0;
  private trippedTurnKey: string | null = null;
  private probeInFlight = false;
  private readonly coalescedWaiters: BreakerWaiter[] = [];

  /** Reports whether the breaker is currently tripped `OPEN` for `turnKey`. */
  isOpenForTurn(turnKey: string): boolean {
    return this.status === "OPEN" && this.trippedTurnKey === turnKey;
  }

  /** Enters the breaker before an LLM call, coalescing concurrent callers during `HALF_OPEN`. */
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

    // status === "HALF_OPEN"
    if (!this.probeInFlight) {
      this.probeInFlight = true;
      return Promise.resolve({ kind: "probe" });
    }

    return new Promise((resolve) => {
      const waiter: BreakerWaiter = {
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
        const waiterIndex = this.coalescedWaiters.indexOf(waiter);
        if (waiterIndex >= 0) {
          this.coalescedWaiters.splice(waiterIndex, 1);
        }
        waiter.cleanupAbort();
        resolve({ kind: "aborted" });
      };
      signal.addEventListener("abort", handleAbort, { once: true });
      this.coalescedWaiters.push(waiter);
    });
  }

  /** Records an HTTP-reachable outcome (`2xx`, refusal, or `4xx` terminal error), closing any probe. */
  recordHttpReachable(wasProbe: boolean): void {
    this.consecutiveFailures = 0;
    this.trippedTurnKey = null;
    if (wasProbe || this.status === "HALF_OPEN") {
      this.status = "CLOSED";
      this.probeInFlight = false;
      this.settleAllWaiters({ kind: "proceed" });
    }
  }

  /** Records a transport-exhausted transient failure, reopening or tripping `OPEN` at threshold. */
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

  /** Releases an aborted or budget-rejected `HALF_OPEN` probe, promoting the next FIFO waiter. */
  abandonProbe(): void {
    if (this.status !== "HALF_OPEN") {
      return;
    }
    this.probeInFlight = false;
    while (this.coalescedWaiters.length > 0) {
      const nextWaiter = this.coalescedWaiters.shift()!;
      if (nextWaiter.settled) {
        continue;
      }
      nextWaiter.settled = true;
      nextWaiter.cleanupAbort();
      this.probeInFlight = true;
      nextWaiter.resolve({ kind: "probe" });
      return;
    }
  }

  /** Resolves all pending coalesced waiters with `decision`. */
  private settleAllWaiters(decision: CircuitBreakerEntry): void {
    while (this.coalescedWaiters.length > 0) {
      const nextWaiter = this.coalescedWaiters.shift()!;
      if (nextWaiter.settled) {
        continue;
      }
      nextWaiter.settled = true;
      nextWaiter.cleanupAbort();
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

/** Resolves the internal runtime state for `handle`, or creates a fresh isolated instance. */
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

/** Returns or initializes the concurrency semaphore for `providerId` with `effectiveConcurrency`. */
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

/** Returns or initializes the 3-state circuit breaker for `providerId`. */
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

  /** Creates a turn token tracker enforcing both `powerLimit` and `roundLimit` independently. */
  constructor(powerLimit: number, roundLimit: number) {
    this.powerLimit = Math.max(0, powerLimit);
    this.roundLimit = Math.max(0, roundLimit);
  }

  /** Total actual tokens consumed and reconciled during this turn so far. */
  get totalSpentTokens(): number {
    return this.actualSpent;
  }

  /** Attempts to reserve `reservationTokens` atomically without blocking. */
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

  /** Waits abort-aware until any in-flight token reservation reconciles or releases. */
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
