/** The ready fallback policy: the plans of the Standard AI for a failed model call (design §2.5.3). */

import type { FallbackPolicy } from "@open-hex/llm-orchestrator";
import type { StandingOrderSummaryDto } from "@open-hex/protocol-types";
import { WasmBridgeError } from "./bridge_errors.js";
import type { TransportModule } from "./bridge_types.js";
import { fallbackPlannersOf } from "./fallback_planners.js";
import type { FallbackPlanners } from "./fallback_planners.js";

/** Options of `createStandardAiFallbackPolicy`. */
export interface StandardAiFallbackPolicyOptions {
  /** The module object of `createTransportModule()` that the orchestrator gets as `wasmModule`. */
  readonly transportModule: TransportModule;
  /** The orchestrator's `createDefaultFallbackPolicy("hold")`. */
  readonly trivialPolicy: FallbackPolicy;
}

/** What the orchestrator gives a policy for the strategic stage. */
type StrategicInput = Parameters<FallbackPolicy["resolveStrategicFallback"]>[0];
/** What a policy answers for the strategic stage. */
type StrategicResolution = Awaited<ReturnType<FallbackPolicy["resolveStrategicFallback"]>>;
/** What the orchestrator gives a policy for one theater. */
type TheaterInput = Parameters<FallbackPolicy["resolveTheaterFallbackPlan"]>[0];
/** What a policy answers for one theater. */
type TheaterResolution = Awaited<ReturnType<FallbackPolicy["resolveTheaterFallbackPlan"]>>;

/** Standing orders as the orchestrator keeps them; field for field a `StandingOrderSummaryDto`. */
type StandingDirectives = TheaterInput["standingDirectives"];

/** The result for a theater that the executor shall hold, without repeating a prior plan. */
const HOLD_THEATER: TheaterResolution = {
  ok: true,
  value: { kind: "policy_mode", plan: null, fallbackMode: "hold", priorPlan: null }
};

/** The failed result that stops the orchestrator's turn; it is never worth a retry. */
function stoppedTurn(message: string): { ok: false; error: { code: "ENGINE_TRANSPORT_ERROR"; message: string; retryable: false } } {
  return { ok: false, error: { code: "ENGINE_TRANSPORT_ERROR", message, retryable: false } };
}

/** Tells whether a planner's refusal says that the turn or the match is gone (design §2.3.4). */
function hasLostTheTurn(thrown: unknown): boolean {
  return (
    thrown instanceof WasmBridgeError &&
    (thrown.details.turn_discarded || thrown.details.match_closed)
  );
}

/** Writes the orchestrator's standing orders as the planner request takes them. */
function asPriorStandingOrders(standingDirectives: StandingDirectives | null): {
  prior_standing_orders?: StandingOrderSummaryDto;
} {
  return standingDirectives === null
    ? {}
    : { prior_standing_orders: standingDirectives as unknown as StandingOrderSummaryDto };
}

/**
 * Asks one planner and turns its plan into the orchestrator's result. Without a planner to call,
 * and on any throw that does not say the turn is gone, the trivial policy answers.
 */
async function resolveThroughPlanner<Plan, Resolution>(
  transportModule: TransportModule,
  askPlanner: (planners: FallbackPlanners) => Plan,
  toResolution: (plan: Plan) => Resolution | Promise<Resolution>,
  askTrivialPolicy: () => Promise<Resolution>
): Promise<Resolution | ReturnType<typeof stoppedTurn>> {
  try {
    const planners = fallbackPlannersOf(transportModule);
    if (planners === null) {
      return await askTrivialPolicy();
    }
    let plan: Plan;
    try {
      plan = askPlanner(planners);
    } catch (thrown) {
      return hasLostTheTurn(thrown)
        ? stoppedTurn("the engine failed while the Standard AI planned; the open turn is gone")
        : await askTrivialPolicy();
    }
    return await toResolution(plan);
  } catch {
    return stoppedTurn("the fallback policy of the caller failed; no plan was made");
  }
}

/**
 * Creates the policy that answers a failed model call with the plans of the Standard AI.
 *
 * @param options - The transport module of the orchestrator that uses the policy, and the
 *   policy to fall back to.
 * @returns A policy named `standard_ai`. It plans on the instance of the newest handle that the
 *   transport module has given out; when that instance is dead or replaced, or no handle was
 *   given out yet, it returns the trivial policy's result. It never throws. When the bridge
 *   says that the open turn is gone (`turn_discarded` or `match_closed`), or the trivial policy
 *   itself fails, its methods return a failed result that is not retryable, so that the
 *   orchestrator stops the turn.
 */
export function createStandardAiFallbackPolicy(
  options: StandardAiFallbackPolicyOptions
): FallbackPolicy {
  const { transportModule, trivialPolicy } = options;

  /** Joins the bridge's actions with the bridge's standing orders, or else the trivial ones. */
  async function strategicResolution(
    input: StrategicInput,
    plan: ReturnType<FallbackPlanners["planStrategicFallback"]>
  ): Promise<StrategicResolution> {
    if (plan.standing_orders !== null) {
      const standingDirectives = plan.standing_orders as unknown as StandingDirectives;
      return { ok: true, value: { additionalStage2Actions: plan.actions, standingDirectives } };
    }
    const trivial = await trivialPolicy.resolveStrategicFallback(input);
    if (!trivial.ok) {
      return trivial;
    }
    const { standingDirectives } = trivial.value;
    return { ok: true, value: { additionalStage2Actions: plan.actions, standingDirectives } };
  }

  return {
    policyId: "standard_ai",
    theaterFallbackMode: "hold",

    /**
     * Answers a failed strategic call: the Standard AI's actions (none after the strategic
     * stage) with its standing orders, or with the trivial policy's standing orders when the
     * AI gave none. Returns the trivial policy's whole result when the bridge cannot plan, and
     * a failed, non-retryable result when the open turn is gone.
     */
    async resolveStrategicFallback(input: StrategicInput): Promise<StrategicResolution> {
      return await resolveThroughPlanner(
        transportModule,
        (planners) =>
          planners.planStrategicFallback({
            side_id: input.sideId,
            major_power_id: input.majorPowerId,
            turn: input.turn,
            ...asPriorStandingOrders(input.strategicBank.active_standing_directives)
          }),
        (plan) => strategicResolution(input, plan),
        () => trivialPolicy.resolveStrategicFallback(input)
      );
    },

    /**
     * Answers a failed theater call with the Standard AI's plan for the theater; the bridge has
     * then applied the theater's garrison orders. Returns "hold" when the AI made no plan or
     * the match has ended, the trivial policy's result when the bridge cannot plan, and a
     * failed, non-retryable result when the open turn is gone.
     */
    async resolveTheaterFallbackPlan(input: TheaterInput): Promise<TheaterResolution> {
      return await resolveThroughPlanner(
        transportModule,
        (planners) =>
          planners.planTheaterFallback({
            side_id: input.sideId,
            major_power_id: input.majorPowerId,
            turn: input.turn,
            theater_command_id: input.theaterCommandId,
            ...asPriorStandingOrders(input.standingDirectives)
          }),
        ({ plan, match_ended: matchEnded }): TheaterResolution =>
          plan === null || matchEnded
            ? HOLD_THEATER
            : { ok: true, value: { kind: "generated_plan", plan } },
        () => trivialPolicy.resolveTheaterFallbackPlan(input)
      );
    }
  };
}
