/**
 * Built-in deterministic Cut 7 `FallbackPolicy` implementation (`"hold"` and
 * `"repeat_prior_plan"`) delegating strategic standing-directive synthesis to
 * Cut 6 (`design.md` §2.2.4, §2.3.1).
 */

import { synthesizeFallbackStandingDirectives } from "@open-hex/agent-prompts-and-memory";
import { errorResult, okResult } from "./shared_helpers.js";
import type {
  FallbackPolicy,
  FallbackPolicyMode,
  OrchestratorResult,
  TheaterFallbackResolution
} from "./types.js";

/** Cut 6 error codes representing `CINV-2` isolation or taint violations. */
const CINV2_ERROR_CODES: ReadonlySet<string> = new Set([
  "TAINTED_GROUND_TRUTH_FIELD",
  "CROSS_FACTION_ISOLATION_VIOLATION",
  "MEMORY_SCOPE_MISMATCH"
]);

/**
 * Creates the built-in deterministic Cut 7 `FallbackPolicy` (`"hold"` or `"repeat_prior_plan"`).
 *
 * Strategic fallback emits zero extra Stage 2 actions and carries forward or synthesizes
 * defensive standing directives via Cut 6 `synthesizeFallbackStandingDirectives`. Theater
 * fallback instructs `TacticalExecutor` to execute the configured policy mode.
 *
 * @param mode - Optional theater fallback mode (defaults to `"hold"`).
 * @returns Configured `FallbackPolicy` implementation.
 */
export function createDefaultFallbackPolicy(
  mode: FallbackPolicyMode = "hold"
): FallbackPolicy {
  const effectiveMode: FallbackPolicyMode =
    mode === "repeat_prior_plan" ? "repeat_prior_plan" : "hold";

  return {
    policyId:
      effectiveMode === "repeat_prior_plan" ? "default_repeat_prior_plan" : "default_hold",
    theaterFallbackMode: effectiveMode,

    async resolveStrategicFallback(input) {
      const synthesized = synthesizeFallbackStandingDirectives(
        input.strategicBank,
        input.fowView,
        input.roleTopology,
        input.majorPowerId,
        input.reasonSummary
      );
      if (!synthesized.ok) {
        const mappedCode = CINV2_ERROR_CODES.has(synthesized.error.code)
          ? "CINV2_ISOLATION_VIOLATION"
          : "ENGINE_TRANSPORT_ERROR";
        return errorResult(mappedCode, synthesized.error.message, false);
      }
      return okResult({
        additionalStage2Actions: [],
        standingDirectives: synthesized.value
      });
    },

    async resolveTheaterFallbackPlan(input): Promise<OrchestratorResult<TheaterFallbackResolution>> {
      return okResult({
        kind: "policy_mode",
        plan: null,
        fallbackMode: effectiveMode,
        priorPlan: input.priorPlan
      });
    }
  };
}
