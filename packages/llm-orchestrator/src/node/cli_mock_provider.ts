/**
 * Built-in deterministic schema-valid offline mock `LlmProviderAdapter` used by
 * `open-hex-cli run --mode mock` and `open-hex-cli step --run-llm-turn --mode mock`
 * (`design.md` §2.3.5).
 */

import type { RoleTopology } from "@open-hex/protocol-types";
import {
  type LlmCallRequest,
  type LlmProviderAdapter,
  type ProviderKind,
  createMockProviderAdapter
} from "@open-hex/llm-orchestrator";
import {
  compareCodePoints,
  isPlainObject,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";

/** Common correlation scope extracted for building one mock seat response. */
interface MockSeatScope {
  readonly sideId: string;
  readonly majorPowerId: string;
  readonly roleId: string;
  readonly turn: number;
  readonly theaterCommandId: string;
  readonly activeTheaters: readonly string[];
}

/** Extracts Bucket 1 `header` fields from an assembled Cut 6 `dynamicContext` string. */
function extractBucketOneHeader(dynamicContext: string): Record<string, unknown> {
  const lines = dynamicContext.split("\n");
  if (lines.length >= 2) {
    const parsed = parseJsonSafely(lines[1]!);
    if (parsed.ok && isPlainObject(parsed.value) && isPlainObject(parsed.value.header)) {
      return parsed.value.header;
    }
  }
  return {};
}

/** Lists sorted active `theater_branch_command` IDs for `majorPowerId` from `roleTopology`. */
function listActiveTheaterIds(roleTopology: RoleTopology, majorPowerId: string): string[] {
  const powerTopology = roleTopology.major_powers[majorPowerId];
  if (!powerTopology) {
    return [];
  }
  return Object.entries(powerTopology.command_tree)
    .filter(([, commandNode]) => commandNode.kind === "theater_branch_command")
    .map(([nodeId]) => nodeId)
    .sort(compareCodePoints);
}

/** Builds a Cut-6-valid Stage 2 `IntelligenceOfficeOutput` payload for `scope`. */
function buildMockIntelligencePayload(scope: MockSeatScope): Record<string, unknown> {
  return {
    side_id: scope.sideId,
    major_power_id: scope.majorPowerId,
    role_id: scope.roleId,
    turn: scope.turn,
    strategic_intel_summary: "Mock intelligence summary: maintaining baseline observation.",
    estimated_enemy_spare_resources: "Unknown reserves.",
    inferred_enemy_priorities: ["Maintain defensive posture"],
    estimated_whereabouts: [],
    sector_assessments: [],
    sector_briefs: scope.activeTheaters.map((theaterId) => ({
      theater_command_id: theaterId,
      threat_summary: "No immediate confirmed assault detected.",
      priority_targets: [],
      suspected_enemy_intent: "Holding current lines."
    }))
  };
}

/** Builds a Cut-6-valid Stage 2 `CivilianLeadershipOutput` payload for `scope`. */
function buildMockCivilianPayload(scope: MockSeatScope): Record<string, unknown> {
  return {
    side_id: scope.sideId,
    major_power_id: scope.majorPowerId,
    role_id: scope.roleId,
    turn: scope.turn,
    strategic_actions: [],
    policy_summary: "Conserving industrial capacity.",
    industrial_outlook: "Production steady.",
    strategic_notes: []
  };
}

/** Builds a Cut-6-valid Stage 2 `HighCommandOutput` payload for `scope`. */
function buildMockHighCommandPayload(scope: MockSeatScope): Record<string, unknown> {
  return {
    side_id: scope.sideId,
    major_power_id: scope.majorPowerId,
    role_id: scope.roleId,
    turn: scope.turn,
    strategic_actions: [],
    standing_directives: {
      national_intent: "Maintain defensive cohesion across all active theaters.",
      theater_directives: scope.activeTheaters.map((theaterId) => ({
        theater_command_id: theaterId,
        posture_guidance: "defensive",
        priority: 5,
        objectives_summary: "Hold assigned positions.",
        constraints: []
      }))
    },
    strategic_notes: []
  };
}

/** Builds a Cut-6-valid Stage 3 `TheaterOperationalOutput` hold payload for `scope`. */
function buildMockOperationalPayload(scope: MockSeatScope): Record<string, unknown> {
  return {
    side_id: scope.sideId,
    major_power_id: scope.majorPowerId,
    theater_command_id: scope.theaterCommandId,
    role_id: scope.roleId,
    turn: scope.turn,
    plan_bundle: {
      operational: {
        major_power_id: scope.majorPowerId,
        theater_command_id: scope.theaterCommandId,
        role_id: scope.roleId,
        turn: scope.turn,
        posture: "defensive",
        objectives: [],
        notes: "Mock hold plan."
      },
      air: null,
      naval: null
    },
    commander_summary: "Holding assigned defensive positions."
  };
}

/** Builds a Cut-6-valid Stage 1 `TheaterStaffReportOutput` payload for `scope`. */
function buildMockReportPayload(scope: MockSeatScope): Record<string, unknown> {
  return {
    side_id: scope.sideId,
    major_power_id: scope.majorPowerId,
    theater_command_id: scope.theaterCommandId,
    role_id: scope.roleId,
    turn: scope.turn,
    sector_status: "holding",
    frontline_assessment: "Mock report: defensive positions steady.",
    logistics_and_supply_summary: "Supply lines intact.",
    enemy_activity_summary: "No major hostile movement observed.",
    recommended_priorities: ["Hold sector lines"],
    resource_requests: []
  };
}

/** Dispatches mock payload construction for the requested role archetype and stage phase. */
function buildMockSeatPayload(
  archetype: LlmCallRequest["archetype"],
  phase: string,
  scope: MockSeatScope
): Record<string, unknown> {
  if (archetype === "intelligence_office") {
    return buildMockIntelligencePayload(scope);
  }
  if (archetype === "civilian_leadership") {
    return buildMockCivilianPayload(scope);
  }
  if (archetype === "high_command") {
    return buildMockHighCommandPayload(scope);
  }
  if (phase === "operational") {
    return buildMockOperationalPayload(scope);
  }
  return buildMockReportPayload(scope);
}

/**
 * Creates the built-in deterministic schema-valid no-op/hold mock provider used by
 * `open-hex-cli run --mode mock` and `open-hex-cli step --run-llm-turn --mode mock`.
 *
 * Accepts `kind` matching a configured `ProviderProfileConfig.kind` so `--mode mock --config`
 * satisfies coordinator provider-kind parity checks offline without making network calls.
 *
 * @param getRoleTopology - Accessor returning the live scenario's `RoleTopology`.
 * @param providerId - Provider identifier bound in the active runtime configuration.
 * @param kind - Provider wire kind to expose on the returned adapter (defaults to `"mock"`).
 * @returns Zero-network `LlmProviderAdapter` producing Cut-6-valid Stage 1–3 outputs.
 */
export function createBuiltInCliMockProvider(
  getRoleTopology: () => RoleTopology,
  providerId = "cli_mock",
  kind: ProviderKind = "mock"
): LlmProviderAdapter {
  return createMockProviderAdapter(
    (request: LlmCallRequest) => {
      const header = extractBucketOneHeader(request.dynamicContext);
      const roleTopology = getRoleTopology();
      const majorPowerId = request.correlation.major_power_id;
      const roleId = request.correlation.role_id;
      const powerTopology = roleTopology.major_powers[majorPowerId];
      const phase = typeof header.phase === "string" ? header.phase : "report";
      const scope: MockSeatScope = {
        sideId:
          typeof header.side_id === "string"
            ? header.side_id
            : powerTopology?.side_id ?? "allies",
        majorPowerId,
        roleId,
        turn: request.correlation.turn_seq,
        theaterCommandId:
          typeof header.theater_command_id === "string"
            ? header.theater_command_id
            : powerTopology?.roles[roleId]?.command_node_id ?? "",
        activeTheaters: listActiveTheaterIds(roleTopology, majorPowerId)
      };

      const payload = buildMockSeatPayload(request.archetype, phase, scope);
      return {
        ok: true,
        value: {
          rawText: JSON.stringify(payload),
          finishReason: "stop",
          usage: { inputTokens: 120, outputTokens: 80, cachedInputTokens: 0 },
          latencyMs: 1,
          modelUsed: "cli-mock-model"
        }
      };
    },
    { providerId, kind }
  );
}
