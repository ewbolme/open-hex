/**
 * Authoritative Draft 2020-12 role output wrapper schemas and internal memory
 * bank validation schemas (`design.md` §2.2.4, §2.3.1, §2.3.5).
 * Statically imports strictly the 3 canonical runtime JSON Schemas from
 * `@open-hex/protocol-types` (`TurnAction`, `TheaterPlanBundle`, `MemoryEnvelope`).
 */

import type { RoleArchetype, StaffStagePhase } from "@open-hex/protocol-types";
import memoryEnvelopeSchemaRaw from "@open-hex/protocol-types/schemas/MemoryEnvelope.schema.json" with { type: "json" };
import theaterPlanBundleSchemaRaw from "@open-hex/protocol-types/schemas/TheaterPlanBundle.schema.json" with { type: "json" };
import turnActionSchemaRaw from "@open-hex/protocol-types/schemas/TurnAction.schema.json" with { type: "json" };
import {
  DEFAULT_MAX_ENTRY_TEXT_BYTES,
  MAX_STAGE2_ACTIONS_PER_ROLE,
  MAX_THEATERS_PER_POWER
} from "./constants.js";
import { LOCAL_DEFS_REF_PREFIX } from "./json_schema_validator.js";
import { pruneUnreachableDefinitions } from "./provider_projection.js";
import {
  cloneJsonValue,
  deepFreeze,
  isPlainObject,
  okResult,
  singleDetailError
} from "./results.js";
import {
  DEFAULT_STAGE2_ACTION_PARTITION,
  isArchetypeCompatibleWithPhase,
  validateStage2ActionPartition
} from "./topology.js";
import type {
  JsonSchemaObject,
  PromptMemoryResult,
  Stage2ActionKind,
  Stage2ActionPartition
} from "./types.js";

/** Canonical Draft 2020-12 schema for `TurnAction`. */
export const TURN_ACTION_SCHEMA: JsonSchemaObject = deepFreeze(
  cloneJsonValue(turnActionSchemaRaw as unknown as JsonSchemaObject)
);

/** Canonical Draft 2020-12 schema for `TheaterPlanBundle`. */
export const THEATER_PLAN_BUNDLE_SCHEMA: JsonSchemaObject = deepFreeze(
  cloneJsonValue(theaterPlanBundleSchemaRaw as unknown as JsonSchemaObject)
);

/** Canonical Draft 2020-12 schema for `MemoryEnvelope`. */
export const MEMORY_ENVELOPE_SCHEMA: JsonSchemaObject = deepFreeze(
  cloneJsonValue(memoryEnvelopeSchemaRaw as unknown as JsonSchemaObject)
);

/** Draft 2020-12 schema URI declared on Cut 6 authoritative schemas. */
const DRAFT_2020_12_URI = "https://json-schema.org/draft/2020-12/schema";

/** Shared canonical identifier string pattern schema. */
const PROTOCOL_ID_SCHEMA: JsonSchemaObject = {
  type: "string",
  pattern: "^[a-z][a-z0-9_-]{0,63}$"
};

/** Shared `uint32` non-negative integer schema. */
const UINT32_SCHEMA: JsonSchemaObject = {
  type: "integer",
  format: "uint32",
  minimum: 0
};

/** Builds a `oneOf` of string `const` literals matching `schemars 1.2.3` enum conventions. */
function stringConstUnion(values: readonly string[]): JsonSchemaObject {
  return {
    oneOf: values.map((literal) => ({ type: "string", const: literal }))
  };
}

/** Builds intelligence sub-record `$defs` shared across Intelligence Office output schemas. */
function buildIntelSubRecordDefinitions(): Record<string, JsonSchemaObject> {
  return {
    EstimatedWhereaboutsEntry: {
      type: "object",
      properties: {
        entity_label: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
        estimated_region: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
        estimated_hex: { anyOf: [{ $ref: "#/$defs/HexCoord" }, { type: "null" }] },
        confidence: stringConstUnion(["low", "medium", "high"]),
        rationale: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
      },
      required: ["entity_label", "estimated_region", "estimated_hex", "confidence", "rationale"],
      additionalProperties: false
    },
    SectorAssessmentEntry: {
      type: "object",
      properties: {
        sector_id: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
        threat_level: stringConstUnion(["low", "moderate", "high", "critical"]),
        strategic_importance: stringConstUnion(["low", "moderate", "high", "critical"]),
        assessment: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
      },
      required: ["sector_id", "threat_level", "strategic_importance", "assessment"],
      additionalProperties: false
    },
    TheaterSectorBrief: {
      type: "object",
      properties: {
        theater_command_id: { $ref: "#/$defs/CommandNodeId" },
        threat_summary: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
        priority_targets: {
          type: "array",
          maxItems: 8,
          items: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
        },
        suspected_enemy_intent: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
      },
      required: [
        "theater_command_id",
        "threat_summary",
        "priority_targets",
        "suspected_enemy_intent"
      ],
      additionalProperties: false
    }
  };
}

/** Builds standing directive and strategic note sub-record `$defs` for Stage 2 outputs. */
function buildDirectiveAndNoteDefinitions(): Record<string, JsonSchemaObject> {
  return {
    TheaterDirectiveEntry: {
      type: "object",
      properties: {
        theater_command_id: { $ref: "#/$defs/CommandNodeId" },
        posture_guidance: { $ref: "#/$defs/OperationalPosture" },
        priority: { type: "integer", minimum: 1, maximum: 5 },
        objectives_summary: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
        constraints: {
          type: "array",
          maxItems: 8,
          items: { type: "string", maxLength: 256 }
        }
      },
      required: [
        "theater_command_id",
        "posture_guidance",
        "priority",
        "objectives_summary",
        "constraints"
      ],
      additionalProperties: false
    },
    StandingDirectivesInput: {
      type: "object",
      properties: {
        national_intent: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
        theater_directives: {
          type: "array",
          maxItems: MAX_THEATERS_PER_POWER,
          items: { $ref: "#/$defs/TheaterDirectiveEntry" }
        }
      },
      required: ["national_intent", "theater_directives"],
      additionalProperties: false
    },
    StrategicMemoryNoteInput: {
      type: "object",
      properties: {
        topic: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
        priority: { type: "integer", minimum: 1, maximum: 5 },
        summary: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
      },
      required: ["topic", "priority", "summary"],
      additionalProperties: false
    }
  };
}

/** Builds shared identifier, geometry, posture, and wrapper sub-record `$defs` for role schemas. */
function buildCommonRoleDefinitions(): Record<string, JsonSchemaObject> {
  const bundleDefinitions = THEATER_PLAN_BUNDLE_SCHEMA.$defs as Record<string, JsonSchemaObject>;
  return {
    SideId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
    MajorPowerId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
    CommandNodeId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
    RoleId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
    HexCoord: cloneJsonValue(bundleDefinitions.HexCoord!),
    OperationalPosture: cloneJsonValue(bundleDefinitions.OperationalPosture!),
    ...buildIntelSubRecordDefinitions(),
    ...buildDirectiveAndNoteDefinitions()
  };
}

/** Builds a filtered `TurnAction` union and `$defs` restricted strictly to `allowedActions`. */
function buildFilteredTurnActionDefinitions(
  allowedActions: readonly Stage2ActionKind[]
): Record<string, JsonSchemaObject> {
  const allowedByDomain = new Map<string, Set<string>>();
  for (let index = 0; index < allowedActions.length; index += 1) {
    const [domain, kind] = allowedActions[index]!.split(":");
    if (domain !== undefined && kind !== undefined) {
      let kindSet = allowedByDomain.get(domain);
      if (kindSet === undefined) {
        kindSet = new Set<string>();
        allowedByDomain.set(domain, kindSet);
      }
      kindSet.add(kind);
    }
  }

  const sourceDefinitions = cloneJsonValue(
    TURN_ACTION_SCHEMA.$defs as Record<string, JsonSchemaObject>
  );
  const sourceDomainBranches = TURN_ACTION_SCHEMA.oneOf as readonly JsonSchemaObject[];
  const keptDomainBranches: JsonSchemaObject[] = [];

  for (let index = 0; index < sourceDomainBranches.length; index += 1) {
    const branch = cloneJsonValue(sourceDomainBranches[index]!);
    const branchProperties = branch.properties as Record<string, JsonSchemaObject>;
    const domainConst = branchProperties.domain?.const;
    if (typeof domainConst !== "string") {
      continue;
    }
    const allowedKinds = allowedByDomain.get(domainConst);
    if (allowedKinds === undefined || allowedKinds.size === 0) {
      continue;
    }

    const actionReference = branchProperties.action?.$ref;
    if (
      typeof actionReference === "string" &&
      actionReference.startsWith(LOCAL_DEFS_REF_PREFIX)
    ) {
      const actionDefinitionName = actionReference.slice(LOCAL_DEFS_REF_PREFIX.length);
      const domainActionDefinition = sourceDefinitions[actionDefinitionName];
      if (
        isPlainObject(domainActionDefinition) &&
        Array.isArray(domainActionDefinition.oneOf)
      ) {
        const filteredVariants = domainActionDefinition.oneOf.filter((variant) => {
          if (!isPlainObject(variant) || !isPlainObject(variant.properties)) {
            return false;
          }
          const kindProperty = variant.properties.kind;
          return (
            isPlainObject(kindProperty) &&
            typeof kindProperty.const === "string" &&
            allowedKinds.has(kindProperty.const)
          );
        });
        sourceDefinitions[actionDefinitionName] = {
          ...domainActionDefinition,
          oneOf: filteredVariants
        };
      }
    }
    keptDomainBranches.push(branch);
  }

  return {
    ...sourceDefinitions,
    TurnAction: {
      description: "Filtered Stage 2 TurnAction subset for this strategic archetype.",
      oneOf: keptDomainBranches
    }
  };
}

/** Builds the `strategic_actions` property schema and merges filtered `TurnAction` definitions when non-empty. */
function buildStrategicActionsProperty(
  allowedActions: readonly Stage2ActionKind[],
  targetDefinitions: Record<string, JsonSchemaObject>
): JsonSchemaObject {
  if (allowedActions.length === 0) {
    return { type: "array", maxItems: 0 };
  }
  const filteredDefinitions = buildFilteredTurnActionDefinitions(allowedActions);
  Object.assign(targetDefinitions, filteredDefinitions);
  return {
    type: "array",
    maxItems: MAX_STAGE2_ACTIONS_PER_ROLE,
    items: { $ref: "#/$defs/TurnAction" }
  };
}

/** Builds the authoritative Draft 2020-12 schema for Stage 1 `TheaterStaffReportOutput`. */
function buildReportOutputSchema(): JsonSchemaObject {
  return pruneUnreachableDefinitions({
    $schema: DRAFT_2020_12_URI,
    title: "TheaterStaffReportOutput",
    type: "object",
    properties: {
      side_id: { $ref: "#/$defs/SideId" },
      major_power_id: { $ref: "#/$defs/MajorPowerId" },
      theater_command_id: { $ref: "#/$defs/CommandNodeId" },
      role_id: { $ref: "#/$defs/RoleId" },
      turn: cloneJsonValue(UINT32_SCHEMA),
      sector_status: stringConstUnion([
        "advancing",
        "holding",
        "pressured",
        "critical",
        "inactive"
      ]),
      frontline_assessment: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
      logistics_and_supply_summary: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
      enemy_activity_summary: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
      recommended_priorities: {
        type: "array",
        maxItems: 8,
        items: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
      },
      resource_requests: {
        type: "array",
        maxItems: 8,
        items: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
      }
    },
    required: [
      "side_id",
      "major_power_id",
      "theater_command_id",
      "role_id",
      "turn",
      "sector_status",
      "frontline_assessment",
      "logistics_and_supply_summary",
      "enemy_activity_summary",
      "recommended_priorities",
      "resource_requests"
    ],
    additionalProperties: false,
    $defs: buildCommonRoleDefinitions()
  });
}

/** Builds the authoritative Draft 2020-12 schema for Stage 2 `IntelligenceOfficeOutput`. */
function buildIntelligenceOutputSchema(): JsonSchemaObject {
  return pruneUnreachableDefinitions({
    $schema: DRAFT_2020_12_URI,
    title: "IntelligenceOfficeOutput",
    type: "object",
    properties: {
      side_id: { $ref: "#/$defs/SideId" },
      major_power_id: { $ref: "#/$defs/MajorPowerId" },
      role_id: { $ref: "#/$defs/RoleId" },
      turn: cloneJsonValue(UINT32_SCHEMA),
      strategic_intel_summary: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
      estimated_enemy_spare_resources: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
      inferred_enemy_priorities: {
        type: "array",
        maxItems: 16,
        items: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES }
      },
      estimated_whereabouts: {
        type: "array",
        maxItems: 32,
        items: { $ref: "#/$defs/EstimatedWhereaboutsEntry" }
      },
      sector_assessments: {
        type: "array",
        maxItems: 32,
        items: { $ref: "#/$defs/SectorAssessmentEntry" }
      },
      sector_briefs: {
        type: "array",
        maxItems: 32,
        items: { $ref: "#/$defs/TheaterSectorBrief" }
      }
    },
    required: [
      "side_id",
      "major_power_id",
      "role_id",
      "turn",
      "strategic_intel_summary",
      "estimated_enemy_spare_resources",
      "inferred_enemy_priorities",
      "estimated_whereabouts",
      "sector_assessments",
      "sector_briefs"
    ],
    additionalProperties: false,
    $defs: buildCommonRoleDefinitions()
  });
}

/** Builds the authoritative Draft 2020-12 schema for Stage 2 `CivilianLeadershipOutput`. */
function buildCivilianLeadershipOutputSchema(
  allowedActions: readonly Stage2ActionKind[]
): JsonSchemaObject {
  const definitions = buildCommonRoleDefinitions();
  const strategicActionsSchema = buildStrategicActionsProperty(allowedActions, definitions);
  return pruneUnreachableDefinitions({
    $schema: DRAFT_2020_12_URI,
    title: "CivilianLeadershipOutput",
    type: "object",
    properties: {
      side_id: { $ref: "#/$defs/SideId" },
      major_power_id: { $ref: "#/$defs/MajorPowerId" },
      role_id: { $ref: "#/$defs/RoleId" },
      turn: cloneJsonValue(UINT32_SCHEMA),
      strategic_actions: strategicActionsSchema,
      policy_summary: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
      industrial_outlook: { type: "string", maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES },
      strategic_notes: {
        type: "array",
        maxItems: 16,
        items: { $ref: "#/$defs/StrategicMemoryNoteInput" }
      }
    },
    required: [
      "side_id",
      "major_power_id",
      "role_id",
      "turn",
      "strategic_actions",
      "policy_summary",
      "industrial_outlook",
      "strategic_notes"
    ],
    additionalProperties: false,
    $defs: definitions
  });
}

/** Builds the authoritative Draft 2020-12 schema for Stage 2 `HighCommandOutput`. */
function buildHighCommandOutputSchema(
  allowedActions: readonly Stage2ActionKind[]
): JsonSchemaObject {
  const definitions = buildCommonRoleDefinitions();
  const strategicActionsSchema = buildStrategicActionsProperty(allowedActions, definitions);
  return pruneUnreachableDefinitions({
    $schema: DRAFT_2020_12_URI,
    title: "HighCommandOutput",
    type: "object",
    properties: {
      side_id: { $ref: "#/$defs/SideId" },
      major_power_id: { $ref: "#/$defs/MajorPowerId" },
      role_id: { $ref: "#/$defs/RoleId" },
      turn: cloneJsonValue(UINT32_SCHEMA),
      strategic_actions: strategicActionsSchema,
      standing_directives: { $ref: "#/$defs/StandingDirectivesInput" },
      strategic_notes: {
        type: "array",
        maxItems: 16,
        items: { $ref: "#/$defs/StrategicMemoryNoteInput" }
      }
    },
    required: [
      "side_id",
      "major_power_id",
      "role_id",
      "turn",
      "strategic_actions",
      "standing_directives",
      "strategic_notes"
    ],
    additionalProperties: false,
    $defs: definitions
  });
}

/** Builds the authoritative Draft 2020-12 schema for Stage 3 `TheaterOperationalOutput`. */
function buildOperationalOutputSchema(): JsonSchemaObject {
  const bundleCopy = cloneJsonValue(THEATER_PLAN_BUNDLE_SCHEMA) as Record<string, unknown>;
  const bundleDefinitions = cloneJsonValue(
    bundleCopy.$defs as Record<string, JsonSchemaObject>
  );
  delete bundleCopy.$defs;
  delete bundleCopy.$schema;

  const definitions: Record<string, JsonSchemaObject> = {
    ...buildCommonRoleDefinitions(),
    ...bundleDefinitions,
    TheaterPlanBundle: bundleCopy
  };

  return pruneUnreachableDefinitions({
    $schema: DRAFT_2020_12_URI,
    title: "TheaterOperationalOutput",
    type: "object",
    properties: {
      side_id: { $ref: "#/$defs/SideId" },
      major_power_id: { $ref: "#/$defs/MajorPowerId" },
      theater_command_id: { $ref: "#/$defs/CommandNodeId" },
      role_id: { $ref: "#/$defs/RoleId" },
      turn: cloneJsonValue(UINT32_SCHEMA),
      plan_bundle: { $ref: "#/$defs/TheaterPlanBundle" },
      commander_summary: {
        type: ["string", "null"],
        maxLength: DEFAULT_MAX_ENTRY_TEXT_BYTES
      }
    },
    required: [
      "side_id",
      "major_power_id",
      "theater_command_id",
      "role_id",
      "turn",
      "plan_bundle",
      "commander_summary"
    ],
    additionalProperties: false,
    $defs: definitions
  });
}

/**
 * Builds and deep-freezes the authoritative Draft 2020-12 local output validation schema for
 * `(archetype, phase)` with unreachable `$defs` pruned and Stage 2 actions filtered strictly
 * to `partition` (defaulting to `DEFAULT_STAGE2_ACTION_PARTITION`).
 *
 * @param archetype - Target role archetype (`theater_branch_commander`, `intelligence_office`, `civilian_leadership`, or `high_command`).
 * @param phase - Target staff stage phase (`report`, `strategic`, or `operational`).
 * @param partition - Optional custom write-disjoint Stage 2 action partition.
 * @returns Deep-frozen Draft 2020-12 schema on success; `INVALID_STAFF_STAGE` for incompatible
 * `(archetype, phase)` pairs; `INVALID_ACTION_PARTITION` when `partition` is invalid.
 */
export function buildRoleOutputSchema(
  archetype: RoleArchetype,
  phase: StaffStagePhase,
  partition?: Stage2ActionPartition
): PromptMemoryResult<JsonSchemaObject> {
  if (!isArchetypeCompatibleWithPhase(archetype, phase)) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Role archetype is incompatible with the requested staff stage phase.",
      "$",
      "INVALID_STAFF_STAGE",
      "The requested (archetype, phase) combination is not valid."
    );
  }

  const partitionResult = validateStage2ActionPartition(
    partition ?? DEFAULT_STAGE2_ACTION_PARTITION
  );
  if (!partitionResult.ok) {
    return partitionResult;
  }

  let schema: JsonSchemaObject;
  if (phase === "report" && archetype === "theater_branch_commander") {
    schema = buildReportOutputSchema();
  } else if (phase === "operational" && archetype === "theater_branch_commander") {
    schema = buildOperationalOutputSchema();
  } else if (phase === "strategic" && archetype === "intelligence_office") {
    schema = buildIntelligenceOutputSchema();
  } else if (phase === "strategic" && archetype === "civilian_leadership") {
    schema = buildCivilianLeadershipOutputSchema(
      partitionResult.value.byArchetype.civilian_leadership
    );
  } else if (phase === "strategic" && archetype === "high_command") {
    schema = buildHighCommandOutputSchema(
      partitionResult.value.byArchetype.high_command
    );
  } else {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Unsupported role archetype and phase combination.",
      "$",
      "INVALID_STAFF_STAGE",
      "No role output schema exists for the requested archetype and phase."
    );
  }

  return okResult(deepFreeze(schema));
}

/** Authoritative Draft 2020-12 schema for validating persisted `IntelMemoryBank` payloads. */
export const INTEL_MEMORY_BANK_SCHEMA: JsonSchemaObject = deepFreeze(
  pruneUnreachableDefinitions({
    $schema: DRAFT_2020_12_URI,
    title: "IntelMemoryBank",
    type: "object",
    properties: {
      bank_kind: { type: "string", const: "intel" },
      side_id: { $ref: "#/$defs/SideId" },
      major_power_id: { $ref: "#/$defs/MajorPowerId" },
      last_updated_turn: cloneJsonValue(UINT32_SCHEMA),
      last_sightings_sync_turn: cloneJsonValue(UINT32_SCHEMA),
      sightings: {
        type: "array",
        items: { $ref: "#/$defs/SightingLedgerEntry" }
      },
      analytical: { $ref: "#/$defs/IntelAnalyticalLayer" }
    },
    required: [
      "bank_kind",
      "side_id",
      "major_power_id",
      "last_updated_turn",
      "last_sightings_sync_turn",
      "sightings",
      "analytical"
    ],
    additionalProperties: false,
    $defs: {
      SideId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      MajorPowerId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      MinorNationId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      CommandNodeId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      UnitTypeId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      HexCoord: cloneJsonValue(
        (THEATER_PLAN_BUNDLE_SCHEMA.$defs as Record<string, JsonSchemaObject>).HexCoord!
      ),
      NationId: cloneJsonValue(
        (THEATER_PLAN_BUNDLE_SCHEMA.$defs as Record<string, JsonSchemaObject>).NationId!
      ),
      SightingLedgerEntry: {
        type: "object",
        properties: {
          entity_kind: stringConstUnion([
            "ground_unit",
            "task_force",
            "air_wing",
            "port_ship",
            "field_hq"
          ]),
          entity_id: cloneJsonValue(PROTOCOL_ID_SCHEMA),
          owner_nation: { $ref: "#/$defs/NationId" },
          unit_type_id: { anyOf: [{ $ref: "#/$defs/UnitTypeId" }, { type: "null" }] },
          ship_count: {
            type: ["integer", "null"],
            format: "uint16",
            minimum: 0,
            maximum: 65_535
          },
          last_seen_hex: { $ref: "#/$defs/HexCoord" },
          first_seen_turn: cloneJsonValue(UINT32_SCHEMA),
          last_seen_turn: cloneJsonValue(UINT32_SCHEMA),
          strength_bps: {
            type: ["integer", "null"],
            format: "uint16",
            minimum: 0,
            maximum: 10_000
          },
          entrenchment: {
            type: ["integer", "null"],
            format: "uint8",
            minimum: 0,
            maximum: 255
          },
          priority_score: cloneJsonValue(UINT32_SCHEMA)
        },
        required: [
          "entity_kind",
          "entity_id",
          "owner_nation",
          "unit_type_id",
          "ship_count",
          "last_seen_hex",
          "first_seen_turn",
          "last_seen_turn",
          "strength_bps",
          "entrenchment",
          "priority_score"
        ],
        additionalProperties: false
      },
      EstimatedWhereaboutsBankEntry: {
        type: "object",
        properties: {
          entity_label: { type: "string" },
          estimated_region: { type: "string" },
          estimated_hex: { anyOf: [{ $ref: "#/$defs/HexCoord" }, { type: "null" }] },
          confidence: stringConstUnion(["low", "medium", "high"]),
          rationale: { type: "string" }
        },
        required: ["entity_label", "estimated_region", "estimated_hex", "confidence", "rationale"],
        additionalProperties: false
      },
      SectorAssessmentBankEntry: {
        type: "object",
        properties: {
          sector_id: { type: "string" },
          threat_level: stringConstUnion(["low", "moderate", "high", "critical"]),
          strategic_importance: stringConstUnion(["low", "moderate", "high", "critical"]),
          assessment: { type: "string" }
        },
        required: ["sector_id", "threat_level", "strategic_importance", "assessment"],
        additionalProperties: false
      },
      TheaterSectorBriefBankEntry: {
        type: "object",
        properties: {
          theater_command_id: { $ref: "#/$defs/CommandNodeId" },
          threat_summary: { type: "string" },
          priority_targets: { type: "array", items: { type: "string" } },
          suspected_enemy_intent: { type: "string" }
        },
        required: [
          "theater_command_id",
          "threat_summary",
          "priority_targets",
          "suspected_enemy_intent"
        ],
        additionalProperties: false
      },
      IntelAnalyticalLayer: {
        type: "object",
        properties: {
          last_analytical_turn: cloneJsonValue(UINT32_SCHEMA),
          strategic_intel_summary: { type: "string" },
          estimated_enemy_spare_resources: { type: "string" },
          inferred_enemy_priorities: { type: "array", items: { type: "string" } },
          estimated_whereabouts: {
            type: "array",
            items: { $ref: "#/$defs/EstimatedWhereaboutsBankEntry" }
          },
          sector_assessments: {
            type: "array",
            items: { $ref: "#/$defs/SectorAssessmentBankEntry" }
          },
          sector_briefs: {
            type: "array",
            items: { $ref: "#/$defs/TheaterSectorBriefBankEntry" }
          }
        },
        required: [
          "last_analytical_turn",
          "strategic_intel_summary",
          "estimated_enemy_spare_resources",
          "inferred_enemy_priorities",
          "estimated_whereabouts",
          "sector_assessments",
          "sector_briefs"
        ],
        additionalProperties: false
      }
    }
  })
);

/** Authoritative Draft 2020-12 schema for validating persisted `StrategicMemoryBank` payloads. */
export const STRATEGIC_MEMORY_BANK_SCHEMA: JsonSchemaObject = deepFreeze(
  pruneUnreachableDefinitions({
    $schema: DRAFT_2020_12_URI,
    title: "StrategicMemoryBank",
    type: "object",
    properties: {
      bank_kind: { type: "string", const: "strategic" },
      side_id: { $ref: "#/$defs/SideId" },
      major_power_id: { $ref: "#/$defs/MajorPowerId" },
      last_updated_turn: cloneJsonValue(UINT32_SCHEMA),
      active_standing_directives: {
        anyOf: [{ $ref: "#/$defs/StandingDirectivesSnapshot" }, { type: "null" }]
      },
      directive_history: {
        type: "array",
        items: { $ref: "#/$defs/StandingDirectivesSnapshot" }
      },
      strategic_notes: {
        type: "array",
        items: { $ref: "#/$defs/StrategicMemoryNote" }
      }
    },
    required: [
      "bank_kind",
      "side_id",
      "major_power_id",
      "last_updated_turn",
      "active_standing_directives",
      "directive_history",
      "strategic_notes"
    ],
    additionalProperties: false,
    $defs: {
      SideId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      MajorPowerId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      CommandNodeId: cloneJsonValue(PROTOCOL_ID_SCHEMA),
      OperationalPosture: cloneJsonValue(
        (THEATER_PLAN_BUNDLE_SCHEMA.$defs as Record<string, JsonSchemaObject>)
          .OperationalPosture!
      ),
      TheaterDirectiveBankEntry: {
        type: "object",
        properties: {
          theater_command_id: { $ref: "#/$defs/CommandNodeId" },
          posture_guidance: { $ref: "#/$defs/OperationalPosture" },
          priority: { type: "integer", minimum: 1, maximum: 5 },
          objectives_summary: { type: "string" },
          constraints: { type: "array", items: { type: "string" } }
        },
        required: [
          "theater_command_id",
          "posture_guidance",
          "priority",
          "objectives_summary",
          "constraints"
        ],
        additionalProperties: false
      },
      StandingDirectivesSnapshot: {
        type: "object",
        properties: {
          side_id: { $ref: "#/$defs/SideId" },
          major_power_id: { $ref: "#/$defs/MajorPowerId" },
          turn: cloneJsonValue(UINT32_SCHEMA),
          source: stringConstUnion([
            "high_command",
            "carried_forward",
            "fallback_synthesized"
          ]),
          fallback_reason: { type: ["string", "null"] },
          national_intent: { type: "string" },
          theater_directives: {
            type: "array",
            items: { $ref: "#/$defs/TheaterDirectiveBankEntry" }
          }
        },
        required: [
          "side_id",
          "major_power_id",
          "turn",
          "source",
          "fallback_reason",
          "national_intent",
          "theater_directives"
        ],
        additionalProperties: false
      },
      StrategicMemoryNote: {
        type: "object",
        properties: {
          id: { type: "string", minLength: 1 },
          turn_recorded: cloneJsonValue(UINT32_SCHEMA),
          author_archetype: stringConstUnion(["civilian_leadership", "high_command"]),
          topic: { type: "string" },
          priority: { type: "integer", minimum: 1, maximum: 5 },
          summary: { type: "string" }
        },
        required: ["id", "turn_recorded", "author_archetype", "topic", "priority", "summary"],
        additionalProperties: false
      }
    }
  })
);
