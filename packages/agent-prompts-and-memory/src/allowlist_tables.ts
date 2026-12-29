/**
 * Single-source-of-truth lightweight production allowlist tables for the five
 * `@open-hex/protocol-types` input DTOs (`FowView`, `TheaterFowSlice`, `TurnEventLog`,
 * `CombatReportLog`, `Stage2aDeltaSummary`) and Cut 6 serialized prompt/memory inputs
 * (`design.md` §2.3.1, §2.3.3, §4.3.1).
 * Tracks nullable and optional property metadata out-of-band via `WeakMap`s so
 * `getProtocolInputAllowlistTables()` preserves exact canonical `ProtocolAllowlistNode` shape.
 */

import { deepFreeze } from "./results.js";
import type { ProtocolAllowlistNode, ProtocolInputDtoName } from "./types.js";

/** Out-of-band map from a parent object's `properties` map to its explicitly nullable property keys. */
const NULLABLE_PROPERTY_SETS = new WeakMap<object, ReadonlySet<string>>();

/** Out-of-band map from a parent object's `properties` map to its explicitly optional property keys. */
const OPTIONAL_PROPERTY_SETS = new WeakMap<object, ReadonlySet<string>>();

/** Options recording out-of-band nullability/optionality without altering `ProtocolAllowlistNode` shape. */
interface ObjectAllowlistMetadataOptions {
  readonly nullable?: readonly string[];
  readonly optional?: readonly string[];
}

/** Leaf descriptor for strings, numbers, booleans, nullables, and string-const enums. */
const PRIMITIVE: ProtocolAllowlistNode = { kind: "primitive" };

/** Constructs an array allowlist descriptor. */
function arrayOf(items: ProtocolAllowlistNode): ProtocolAllowlistNode {
  return { kind: "array", items };
}

/** Constructs a record/map allowlist descriptor. */
function recordOf(values: ProtocolAllowlistNode): ProtocolAllowlistNode {
  return { kind: "record", values };
}

/** Constructs a closed object allowlist descriptor and records out-of-band nullable/optional keys. */
function objectOf(
  properties: Readonly<Record<string, ProtocolAllowlistNode>>,
  metadata?: ObjectAllowlistMetadataOptions
): ProtocolAllowlistNode {
  if (metadata?.nullable && metadata.nullable.length > 0) {
    NULLABLE_PROPERTY_SETS.set(properties, new Set(metadata.nullable));
  }
  if (metadata?.optional && metadata.optional.length > 0) {
    OPTIONAL_PROPERTY_SETS.set(properties, new Set(metadata.optional));
  }
  return { kind: "object", properties };
}

/** Constructs a tagged-union allowlist descriptor and registers variant nullable/optional properties out-of-band. */
function taggedUnionOf(
  discriminator: string,
  variants: Readonly<Record<string, Readonly<Record<string, ProtocolAllowlistNode>>>>,
  variantMetadata?: Readonly<Record<string, ObjectAllowlistMetadataOptions>>
): ProtocolAllowlistNode {
  if (variantMetadata !== undefined) {
    for (const variantKey of Object.keys(variantMetadata)) {
      const variantProperties = variants[variantKey];
      const metadata = variantMetadata[variantKey];
      if (variantProperties === undefined || metadata === undefined) {
        continue;
      }
      if (metadata.nullable && metadata.nullable.length > 0) {
        NULLABLE_PROPERTY_SETS.set(variantProperties, new Set(metadata.nullable));
      }
      if (metadata.optional && metadata.optional.length > 0) {
        OPTIONAL_PROPERTY_SETS.set(variantProperties, new Set(metadata.optional));
      }
    }
  }
  return { kind: "tagged_union", discriminator, variants };
}

/**
 * Reports whether `propertyKey` on an allowlist object's `propertiesMap` permits `null`.
 *
 * @param propertiesMap - Canonical `properties` map object from a `ProtocolAllowlistNode`.
 * @param propertyKey - Schema-defined property name to query.
 * @returns `true` when `null` is permitted for `propertyKey`.
 */
export function isAllowlistPropertyNullable(
  propertiesMap: object,
  propertyKey: string
): boolean {
  const nullableSet = NULLABLE_PROPERTY_SETS.get(propertiesMap);
  return nullableSet !== undefined && nullableSet.has(propertyKey);
}

/**
 * Reports whether `propertyKey` on an allowlist object's `propertiesMap` may be omitted or `undefined`.
 *
 * @param propertiesMap - Canonical `properties` map object from a `ProtocolAllowlistNode`.
 * @param propertyKey - Schema-defined property name to query.
 * @returns `true` when omitting `propertyKey` or passing `undefined` is permitted.
 */
export function isAllowlistPropertyOptional(
  propertiesMap: object,
  propertyKey: string
): boolean {
  const optionalSet = OPTIONAL_PROPERTY_SETS.get(propertiesMap);
  return optionalSet !== undefined && optionalSet.has(propertyKey);
}

/** Allowlist descriptor for `HexCoord`. */
const HEX_COORD_NODE = objectOf({
  x: PRIMITIVE,
  y: PRIMITIVE
});

/** Allowlist descriptor for `HexRect`. */
const HEX_RECT_NODE = objectOf({
  max_x: PRIMITIVE,
  max_y: PRIMITIVE,
  min_x: PRIMITIVE,
  min_y: PRIMITIVE
});

/** Allowlist descriptor for tagged union `NationId`. */
const NATION_ID_NODE = taggedUnionOf("kind", {
  major: { id: PRIMITIVE, kind: PRIMITIVE },
  minor: { id: PRIMITIVE, kind: PRIMITIVE }
});

/** Allowlist descriptor for `InitialAlignment`. */
const INITIAL_ALIGNMENT_NODE = objectOf({
  bps: PRIMITIVE,
  side: PRIMITIVE
});

/** Allowlist descriptor for `MajorPowerPublicView`. */
const MAJOR_POWER_PUBLIC_NODE = objectOf(
  {
    belligerent: PRIMITIVE,
    capital_hex: HEX_COORD_NODE,
    capitulated: PRIMITIVE,
    mobilization_bps: PRIMITIVE,
    morale_bps: PRIMITIVE,
    side_id: PRIMITIVE
  },
  {
    nullable: ["mobilization_bps", "morale_bps"],
    optional: ["mobilization_bps", "morale_bps"]
  }
);

/** Allowlist descriptor for `MinorNationPublicView`. */
const MINOR_NATION_PUBLIC_NODE = objectOf(
  {
    alignment: INITIAL_ALIGNMENT_NODE,
    belligerent: PRIMITIVE,
    capital_hex: HEX_COORD_NODE,
    capitulated: PRIMITIVE,
    controlling_major_power: PRIMITIVE,
    default_command_node_id: PRIMITIVE,
    mobilization_bps: PRIMITIVE,
    morale_bps: PRIMITIVE,
    side_id: PRIMITIVE,
    spawned: PRIMITIVE
  },
  {
    nullable: [
      "alignment",
      "controlling_major_power",
      "default_command_node_id",
      "mobilization_bps",
      "morale_bps"
    ],
    optional: [
      "alignment",
      "controlling_major_power",
      "default_command_node_id",
      "mobilization_bps",
      "morale_bps"
    ]
  }
);

/** Allowlist descriptor for `FowDiplomacyView`. */
const FOW_DIPLOMACY_NODE = objectOf({
  major_powers: recordOf(MAJOR_POWER_PUBLIC_NODE),
  minor_nations: recordOf(MINOR_NATION_PUBLIC_NODE),
  pending_decisions: recordOf(PRIMITIVE)
});

/** Allowlist descriptor for `PowerEconomyView`. */
const POWER_ECONOMY_NODE = objectOf({
  available_ic: PRIMITIVE,
  fuel: PRIMITIVE,
  last_ic_headroom_bps: PRIMITIVE,
  manpower: PRIMITIVE,
  materials: recordOf(PRIMITIVE)
});

/** Allowlist descriptor for `ProductionQueueItemView`. */
const PRODUCTION_QUEUE_ITEM_NODE = objectOf({
  command_node_id: PRIMITIVE,
  owner_nation: NATION_ID_NODE,
  remaining_ic: PRIMITIVE,
  target_hex: HEX_COORD_NODE,
  total_ic: PRIMITIVE,
  unit_type_id: PRIMITIVE
});

/** Allowlist descriptor for `FowEconomyView`. */
const FOW_ECONOMY_NODE = objectOf({
  convoy_interdiction_bps: recordOf(PRIMITIVE),
  production_queue: recordOf(arrayOf(PRODUCTION_QUEUE_ITEM_NODE)),
  stockpiles: recordOf(POWER_ECONOMY_NODE),
  tech_progress_ic: recordOf(recordOf(PRIMITIVE)),
  unlocked_tech_tier: recordOf(recordOf(PRIMITIVE))
});

/** Allowlist descriptor for `CombatSupportView`. */
const COMBAT_SUPPORT_NODE = objectOf({
  attacker_side: PRIMITIVE,
  cas_attack_bonus_bps: PRIMITIVE,
  cas_defense_penalty_bps: PRIMITIVE,
  shore_bombardment_attack_bonus_bps: PRIMITIVE,
  shore_bombardment_defense_penalty_bps: PRIMITIVE,
  supporting_air_wings: arrayOf(PRIMITIVE),
  supporting_task_forces: arrayOf(PRIMITIVE),
  target_hex: HEX_COORD_NODE
});

/** Allowlist descriptor for `FowHexView`. */
const FOW_HEX_NODE = objectOf(
  {
    air_interdiction: PRIMITIVE,
    civilian_factories: PRIMITIVE,
    coord: HEX_COORD_NODE,
    fort_level: PRIMITIVE,
    hex_id: PRIMITIVE,
    infra_damage: PRIMITIVE,
    military_factories: PRIMITIVE,
    mine_developed: PRIMITIVE,
    owner: NATION_ID_NODE,
    supply_level: PRIMITIVE,
    visibility: PRIMITIVE
  },
  {
    nullable: [
      "air_interdiction",
      "civilian_factories",
      "fort_level",
      "infra_damage",
      "military_factories",
      "mine_developed",
      "owner",
      "supply_level"
    ],
    optional: [
      "air_interdiction",
      "civilian_factories",
      "fort_level",
      "infra_damage",
      "military_factories",
      "mine_developed",
      "owner",
      "supply_level"
    ]
  }
);

/** Allowlist descriptor for tagged union `CommandNodeKind`. */
const COMMAND_NODE_KIND_NODE = taggedUnionOf("kind", {
  field_hq: { hex: HEX_COORD_NODE, kind: PRIMITIVE },
  national_high_command: { kind: PRIMITIVE },
  theater_branch_command: { kind: PRIMITIVE }
});

/** Allowlist descriptor for `CommandNodeState`. */
const COMMAND_NODE_STATE_NODE = objectOf(
  {
    kind: COMMAND_NODE_KIND_NODE,
    major_power_id: PRIMITIVE,
    parent: PRIMITIVE
  },
  { nullable: ["parent"], optional: ["parent"] }
);

/** Allowlist descriptor for tagged union `GroundUnitLocationView`. */
const GROUND_UNIT_LOCATION_NODE = taggedUnionOf("kind", {
  embarked: { kind: PRIMITIVE, task_force_id: PRIMITIVE },
  land_hex: { coord: HEX_COORD_NODE, kind: PRIMITIVE }
});

/** Allowlist descriptor for `DetailedGroundUnitView`. */
const DETAILED_GROUND_UNIT_NODE = objectOf({
  command_node_id: PRIMITIVE,
  entrenchment: PRIMITIVE,
  has_acted: PRIMITIVE,
  location: GROUND_UNIT_LOCATION_NODE,
  movement_points_remaining: PRIMITIVE,
  owner_nation: NATION_ID_NODE,
  refit_tier: PRIMITIVE,
  strength_bps: PRIMITIVE,
  unit_id: PRIMITIVE,
  unit_type_id: PRIMITIVE,
  veterancy_tier: PRIMITIVE,
  veterancy_xp: PRIMITIVE
});

/** Allowlist descriptor for `DetailedPortShipView`. */
const DETAILED_PORT_SHIP_NODE = objectOf({
  command_node_id: PRIMITIVE,
  hp_bps: PRIMITIVE,
  owner_nation: NATION_ID_NODE,
  port_hex: HEX_COORD_NODE,
  refit_tier: PRIMITIVE,
  ship_id: PRIMITIVE,
  unit_type_id: PRIMITIVE,
  veterancy_tier: PRIMITIVE,
  veterancy_xp: PRIMITIVE
});

/** Allowlist descriptor for `DetailedShipView`. */
const DETAILED_SHIP_NODE = objectOf({
  hp_bps: PRIMITIVE,
  owner_nation: NATION_ID_NODE,
  refit_tier: PRIMITIVE,
  ship_id: PRIMITIVE,
  unit_type_id: PRIMITIVE,
  veterancy_tier: PRIMITIVE,
  veterancy_xp: PRIMITIVE
});

/** Allowlist descriptor for `ConvoyMissionAssignment`. */
const CONVOY_MISSION_ASSIGNMENT_NODE = objectOf({
  mission: PRIMITIVE,
  route_id: PRIMITIVE
});

/** Allowlist descriptor for `DetailedTaskForceView`. */
const DETAILED_TASK_FORCE_NODE = objectOf(
  {
    command_node_id: PRIMITIVE,
    convoy_mission: CONVOY_MISSION_ASSIGNMENT_NODE,
    embarked_ground_units: arrayOf(PRIMITIVE),
    has_acted: PRIMITIVE,
    movement_points_remaining: PRIMITIVE,
    owner_nation: NATION_ID_NODE,
    sea_hex: HEX_COORD_NODE,
    ships: arrayOf(DETAILED_SHIP_NODE),
    task_force_id: PRIMITIVE
  },
  { nullable: ["convoy_mission"], optional: ["convoy_mission"] }
);

/** Allowlist descriptor for `ActiveAirDirectiveView`. */
const ACTIVE_AIR_DIRECTIVE_NODE = objectOf({
  directive: PRIMITIVE,
  radius_hexes: PRIMITIVE,
  target_hex: HEX_COORD_NODE
});

/** Allowlist descriptor for `DetailedAirWingView`. */
const DETAILED_AIR_WING_NODE = objectOf(
  {
    air_wing_id: PRIMITIVE,
    airfield_hex: HEX_COORD_NODE,
    command_node_id: PRIMITIVE,
    directive: ACTIVE_AIR_DIRECTIVE_NODE,
    has_acted: PRIMITIVE,
    owner_nation: NATION_ID_NODE,
    refit_tier: PRIMITIVE,
    strength_bps: PRIMITIVE,
    unit_type_id: PRIMITIVE,
    veterancy_tier: PRIMITIVE,
    veterancy_xp: PRIMITIVE
  },
  { nullable: ["directive"], optional: ["directive"] }
);

/** Allowlist descriptor for `FixedAttachmentView`. */
const FIXED_ATTACHMENT_NODE = objectOf({
  aa_rating: PRIMITIVE,
  coastal_battery: PRIMITIVE,
  fort_bonus: PRIMITIVE,
  hex: HEX_COORD_NODE,
  id: PRIMITIVE,
  owner_power: PRIMITIVE
});

/** Allowlist descriptor for `SpottedGroundUnitView`. */
const SPOTTED_GROUND_UNIT_NODE = objectOf({
  entrenchment: PRIMITIVE,
  hex: HEX_COORD_NODE,
  owner_nation: NATION_ID_NODE,
  strength_bps: PRIMITIVE,
  unit_id: PRIMITIVE,
  unit_type_id: PRIMITIVE
});

/** Allowlist descriptor for `SpottedPortShipView`. */
const SPOTTED_PORT_SHIP_NODE = objectOf({
  hp_bps: PRIMITIVE,
  owner_nation: NATION_ID_NODE,
  port_hex: HEX_COORD_NODE,
  ship_id: PRIMITIVE,
  unit_type_id: PRIMITIVE
});

/** Allowlist descriptor for `SpottedShipSummaryView`. */
const SPOTTED_SHIP_SUMMARY_NODE = objectOf({
  hp_bps: PRIMITIVE,
  owner_nation: NATION_ID_NODE,
  ship_id: PRIMITIVE,
  unit_type_id: PRIMITIVE
});

/** Allowlist descriptor for `SpottedTaskForceView`. */
const SPOTTED_TASK_FORCE_NODE = objectOf({
  owner_nation: NATION_ID_NODE,
  sea_hex: HEX_COORD_NODE,
  ship_count: PRIMITIVE,
  ships: arrayOf(SPOTTED_SHIP_SUMMARY_NODE),
  task_force_id: PRIMITIVE
});

/** Allowlist descriptor for `SpottedAirWingView`. */
const SPOTTED_AIR_WING_NODE = objectOf({
  air_wing_id: PRIMITIVE,
  airfield_hex: HEX_COORD_NODE,
  owner_nation: NATION_ID_NODE,
  strength_bps: PRIMITIVE,
  unit_type_id: PRIMITIVE
});

/** Allowlist descriptor for `SpottedFieldHqView`. */
const SPOTTED_FIELD_HQ_NODE = objectOf({
  command_node_id: PRIMITIVE,
  hex: HEX_COORD_NODE,
  major_power_id: PRIMITIVE
});

/** Allowlist descriptor for `FilteredDomainEvent` tagged union. */
const FILTERED_DOMAIN_EVENT_NODE = taggedUnionOf(
  "kind",
  {
    facility_reconciled: {
      destroyed_air_wings: arrayOf(PRIMITIVE),
      destroyed_ships: arrayOf(PRIMITIVE),
      hex: HEX_COORD_NODE,
      kind: PRIMITIVE,
      relocated_air_wings: arrayOf(PRIMITIVE),
      relocated_ships: arrayOf(PRIMITIVE)
    },
    hex_captured: {
      has_airfield: PRIMITIVE,
      has_port: PRIMITIVE,
      hex: HEX_COORD_NODE,
      kind: PRIMITIVE,
      new_owner: NATION_ID_NODE,
      old_owner: NATION_ID_NODE
    },
    minor_aligned: {
      command_node_id: PRIMITIVE,
      controlling_major_power: PRIMITIVE,
      kind: PRIMITIVE,
      minor_nation_id: PRIMITIVE
    },
    minor_spawned: {
      command_node_id: PRIMITIVE,
      controlling_major_power: PRIMITIVE,
      kind: PRIMITIVE,
      minor_nation_id: PRIMITIVE
    },
    nation_capitulated: {
      kind: PRIMITIVE,
      nation: NATION_ID_NODE,
      victor_side: PRIMITIVE
    },
    non_combat_sea_contact: {
      halted_hex: HEX_COORD_NODE,
      kind: PRIMITIVE,
      neutral_hex: HEX_COORD_NODE,
      task_force_id: PRIMITIVE
    },
    surprise_encounter: {
      halting_hex: HEX_COORD_NODE,
      kind: PRIMITIVE,
      moving_unit_id: PRIMITIVE,
      spotted_enemy_hex: HEX_COORD_NODE,
      spotted_enemy_unit_id: PRIMITIVE
    },
    victory_triggered: {
      kind: PRIMITIVE,
      winner: PRIMITIVE
    },
    war_entered: {
      kind: PRIMITIVE,
      nation: NATION_ID_NODE,
      side_id: PRIMITIVE
    },
    zoc_contact: {
      contact_hexes: arrayOf(HEX_COORD_NODE),
      halted_hex: HEX_COORD_NODE,
      kind: PRIMITIVE,
      moving_unit_id: PRIMITIVE
    }
  },
  {
    hex_captured: { nullable: ["old_owner"], optional: ["old_owner"] },
    minor_aligned: { nullable: ["command_node_id"], optional: ["command_node_id"] },
    minor_spawned: { nullable: ["command_node_id"], optional: ["command_node_id"] },
    surprise_encounter: { nullable: ["halting_hex"], optional: ["halting_hex"] }
  }
);

/** Allowlist descriptor for `CombatParticipantRef` tagged union. */
const COMBAT_PARTICIPANT_REF_NODE = taggedUnionOf("kind", {
  air_wing: { id: PRIMITIVE, kind: PRIMITIVE },
  fixed_attachment: { id: PRIMITIVE, kind: PRIMITIVE },
  ground_unit: { id: PRIMITIVE, kind: PRIMITIVE },
  ship: { id: PRIMITIVE, kind: PRIMITIVE },
  task_force: { id: PRIMITIVE, kind: PRIMITIVE }
});

/** Allowlist descriptor for `CombatReport`. */
const COMBAT_REPORT_NODE = objectOf(
  {
    attacker_destroyed: arrayOf(COMBAT_PARTICIPANT_REF_NODE),
    attacker_losses_bps: PRIMITIVE,
    attacker_nations: arrayOf(NATION_ID_NODE),
    attacker_participants: arrayOf(COMBAT_PARTICIPANT_REF_NODE),
    attacker_side: PRIMITIVE,
    cas_applied: PRIMITIVE,
    defender_destroyed: arrayOf(COMBAT_PARTICIPANT_REF_NODE),
    defender_losses_bps: PRIMITIVE,
    defender_nations: arrayOf(NATION_ID_NODE),
    defender_participants: arrayOf(COMBAT_PARTICIPANT_REF_NODE),
    defender_side: PRIMITIVE,
    domain: PRIMITIVE,
    hex: HEX_COORD_NODE,
    hex_captured: PRIMITIVE,
    infra_damage_delta: PRIMITIVE,
    own_combat_support_summary: COMBAT_SUPPORT_NODE,
    report_seq: PRIMITIVE,
    shore_bombardment_applied: PRIMITIVE,
    turn: PRIMITIVE
  },
  {
    nullable: ["own_combat_support_summary"],
    optional: ["own_combat_support_summary"]
  }
);

/** Frozen recursive allowlist tables for the five audited `@open-hex/protocol-types` input DTOs. */
export const PROTOCOL_INPUT_ALLOWLIST_TABLES: Readonly<
  Record<ProtocolInputDtoName, ProtocolAllowlistNode>
> = deepFreeze({
  FowView: objectOf(
    {
      active_power: PRIMITIVE,
      active_side: PRIMITIVE,
      combat_support: COMBAT_SUPPORT_NODE,
      diplomacy: FOW_DIPLOMACY_NODE,
      economy: FOW_ECONOMY_NODE,
      friendly_air_wings: recordOf(DETAILED_AIR_WING_NODE),
      friendly_command_nodes: recordOf(COMMAND_NODE_STATE_NODE),
      friendly_fixed_attachments: recordOf(FIXED_ATTACHMENT_NODE),
      friendly_ground_units: recordOf(DETAILED_GROUND_UNIT_NODE),
      friendly_port_ships: recordOf(DETAILED_PORT_SHIP_NODE),
      friendly_task_forces: recordOf(DETAILED_TASK_FORCE_NODE),
      hexes: arrayOf(FOW_HEX_NODE),
      map_height: PRIMITIVE,
      map_width: PRIMITIVE,
      spotted_air_wings: recordOf(SPOTTED_AIR_WING_NODE),
      spotted_field_hqs: recordOf(SPOTTED_FIELD_HQ_NODE),
      spotted_fixed_attachments: recordOf(FIXED_ATTACHMENT_NODE),
      spotted_ground_units: recordOf(SPOTTED_GROUND_UNIT_NODE),
      spotted_port_ships: recordOf(SPOTTED_PORT_SHIP_NODE),
      spotted_task_forces: recordOf(SPOTTED_TASK_FORCE_NODE),
      state_revision: PRIMITIVE,
      turn: PRIMITIVE,
      victor: PRIMITIVE,
      viewing_side: PRIMITIVE,
      weather_zones: recordOf(PRIMITIVE)
    },
    { nullable: ["combat_support", "victor"], optional: ["combat_support", "victor"] }
  ),
  TheaterFowSlice: objectOf(
    {
      active_power: PRIMITIVE,
      active_side: PRIMITIVE,
      allied_in_ao_ground_units: recordOf(DETAILED_GROUND_UNIT_NODE),
      ao_bounds: HEX_RECT_NODE,
      diplomacy: FOW_DIPLOMACY_NODE,
      friendly_fixed_attachments: recordOf(FIXED_ATTACHMENT_NODE),
      hexes: arrayOf(FOW_HEX_NODE),
      major_power_id: PRIMITIVE,
      spotted_air_wings: recordOf(SPOTTED_AIR_WING_NODE),
      spotted_field_hqs: recordOf(SPOTTED_FIELD_HQ_NODE),
      spotted_fixed_attachments: recordOf(FIXED_ATTACHMENT_NODE),
      spotted_ground_units: recordOf(SPOTTED_GROUND_UNIT_NODE),
      spotted_port_ships: recordOf(SPOTTED_PORT_SHIP_NODE),
      spotted_task_forces: recordOf(SPOTTED_TASK_FORCE_NODE),
      state_revision: PRIMITIVE,
      subtree_air_wings: recordOf(DETAILED_AIR_WING_NODE),
      subtree_command_nodes: recordOf(COMMAND_NODE_STATE_NODE),
      subtree_ground_units: recordOf(DETAILED_GROUND_UNIT_NODE),
      subtree_port_ships: recordOf(DETAILED_PORT_SHIP_NODE),
      subtree_task_forces: recordOf(DETAILED_TASK_FORCE_NODE),
      theater_node_id: PRIMITIVE,
      turn: PRIMITIVE,
      victor: PRIMITIVE,
      viewing_side: PRIMITIVE,
      weather_zones: recordOf(PRIMITIVE)
    },
    { nullable: ["ao_bounds", "victor"], optional: ["ao_bounds", "victor"] }
  ),
  TurnEventLog: objectOf({
    entries: arrayOf(
      objectOf({
        event: FILTERED_DOMAIN_EVENT_NODE,
        sequence: PRIMITIVE
      })
    ),
    truncated_count: PRIMITIVE,
    turn: PRIMITIVE,
    viewing_side: PRIMITIVE
  }),
  CombatReportLog: objectOf({
    reports: arrayOf(COMBAT_REPORT_NODE),
    truncated_count: PRIMITIVE,
    turn: PRIMITIVE,
    viewing_side: PRIMITIVE
  }),
  Stage2aDeltaSummary: objectOf({
    available_ic_delta: PRIMITIVE,
    belligerent_changed_to_true: arrayOf(NATION_ID_NODE),
    committed_action_count: PRIMITIVE,
    economy_after: POWER_ECONOMY_NODE,
    economy_before: POWER_ECONOMY_NODE,
    fuel_delta: PRIMITIVE,
    major_power_id: PRIMITIVE,
    manpower_delta: PRIMITIVE,
    material_deltas: recordOf(PRIMITIVE),
    newly_queued_production_count: PRIMITIVE,
    resolved_pending_decisions: arrayOf(PRIMITIVE),
    turn: PRIMITIVE,
    unlocked_tech_tier_changes: recordOf(PRIMITIVE)
  })
});

/** Allowlist descriptor for `TheaterStaffReportOutput`. */
export const STAGE1_REPORT_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf({
    enemy_activity_summary: PRIMITIVE,
    frontline_assessment: PRIMITIVE,
    logistics_and_supply_summary: PRIMITIVE,
    major_power_id: PRIMITIVE,
    recommended_priorities: arrayOf(PRIMITIVE),
    resource_requests: arrayOf(PRIMITIVE),
    role_id: PRIMITIVE,
    sector_status: PRIMITIVE,
    side_id: PRIMITIVE,
    theater_command_id: PRIMITIVE,
    turn: PRIMITIVE
  })
);

/** Allowlist descriptor for `EstimatedWhereaboutsEntry`. */
const ESTIMATED_WHEREABOUTS_ALLOWLIST = objectOf(
  {
    confidence: PRIMITIVE,
    entity_label: PRIMITIVE,
    estimated_hex: HEX_COORD_NODE,
    estimated_region: PRIMITIVE,
    rationale: PRIMITIVE
  },
  { nullable: ["estimated_hex"] }
);

/** Allowlist descriptor for `SectorAssessmentEntry`. */
const SECTOR_ASSESSMENT_ALLOWLIST = objectOf({
  assessment: PRIMITIVE,
  sector_id: PRIMITIVE,
  strategic_importance: PRIMITIVE,
  threat_level: PRIMITIVE
});

/** Allowlist descriptor for `TheaterSectorBrief`. */
const THEATER_SECTOR_BRIEF_ALLOWLIST = objectOf({
  priority_targets: arrayOf(PRIMITIVE),
  suspected_enemy_intent: PRIMITIVE,
  theater_command_id: PRIMITIVE,
  threat_summary: PRIMITIVE
});

/** Allowlist descriptor for `IntelligenceOfficeOutput`. */
export const INTELLIGENCE_OUTPUT_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf({
    estimated_enemy_spare_resources: PRIMITIVE,
    estimated_whereabouts: arrayOf(ESTIMATED_WHEREABOUTS_ALLOWLIST),
    inferred_enemy_priorities: arrayOf(PRIMITIVE),
    major_power_id: PRIMITIVE,
    role_id: PRIMITIVE,
    sector_assessments: arrayOf(SECTOR_ASSESSMENT_ALLOWLIST),
    sector_briefs: arrayOf(THEATER_SECTOR_BRIEF_ALLOWLIST),
    side_id: PRIMITIVE,
    strategic_intel_summary: PRIMITIVE,
    turn: PRIMITIVE
  })
);

/** Allowlist descriptor for `ScopedTheaterSectorBrief`. */
export const SCOPED_SECTOR_BRIEF_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf({
    brief: THEATER_SECTOR_BRIEF_ALLOWLIST,
    major_power_id: PRIMITIVE,
    side_id: PRIMITIVE,
    turn: PRIMITIVE
  })
);

/** Allowlist descriptor for `TheaterDirectiveEntry`. */
const THEATER_DIRECTIVE_ALLOWLIST = objectOf({
  constraints: arrayOf(PRIMITIVE),
  objectives_summary: PRIMITIVE,
  posture_guidance: PRIMITIVE,
  priority: PRIMITIVE,
  theater_command_id: PRIMITIVE
});

/** Allowlist descriptor for `StandingDirectivesInput`. */
export const STANDING_DIRECTIVES_INPUT_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf({
    national_intent: PRIMITIVE,
    theater_directives: arrayOf(THEATER_DIRECTIVE_ALLOWLIST)
  })
);

/** Allowlist descriptor for `StandingDirectivesSnapshot`. */
export const STANDING_DIRECTIVES_SNAPSHOT_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf(
    {
      fallback_reason: PRIMITIVE,
      major_power_id: PRIMITIVE,
      national_intent: PRIMITIVE,
      side_id: PRIMITIVE,
      source: PRIMITIVE,
      theater_directives: arrayOf(THEATER_DIRECTIVE_ALLOWLIST),
      turn: PRIMITIVE
    },
    { nullable: ["fallback_reason"] }
  )
);

/** Allowlist descriptor for `IntelMemoryBank`. */
export const INTEL_MEMORY_BANK_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf({
    analytical: objectOf({
      estimated_enemy_spare_resources: PRIMITIVE,
      estimated_whereabouts: arrayOf(ESTIMATED_WHEREABOUTS_ALLOWLIST),
      inferred_enemy_priorities: arrayOf(PRIMITIVE),
      last_analytical_turn: PRIMITIVE,
      sector_assessments: arrayOf(SECTOR_ASSESSMENT_ALLOWLIST),
      sector_briefs: arrayOf(THEATER_SECTOR_BRIEF_ALLOWLIST),
      strategic_intel_summary: PRIMITIVE
    }),
    bank_kind: PRIMITIVE,
    last_sightings_sync_turn: PRIMITIVE,
    last_updated_turn: PRIMITIVE,
    major_power_id: PRIMITIVE,
    side_id: PRIMITIVE,
    sightings: arrayOf(
      objectOf(
        {
          entity_id: PRIMITIVE,
          entity_kind: PRIMITIVE,
          entrenchment: PRIMITIVE,
          first_seen_turn: PRIMITIVE,
          last_seen_hex: HEX_COORD_NODE,
          last_seen_turn: PRIMITIVE,
          owner_nation: NATION_ID_NODE,
          priority_score: PRIMITIVE,
          ship_count: PRIMITIVE,
          strength_bps: PRIMITIVE,
          unit_type_id: PRIMITIVE
        },
        { nullable: ["entrenchment", "ship_count", "strength_bps", "unit_type_id"] }
      )
    )
  })
);

/** Allowlist descriptor for `StrategicMemoryBank`. */
export const STRATEGIC_MEMORY_BANK_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf(
    {
      active_standing_directives: STANDING_DIRECTIVES_SNAPSHOT_ALLOWLIST,
      bank_kind: PRIMITIVE,
      directive_history: arrayOf(STANDING_DIRECTIVES_SNAPSHOT_ALLOWLIST),
      last_updated_turn: PRIMITIVE,
      major_power_id: PRIMITIVE,
      side_id: PRIMITIVE,
      strategic_notes: arrayOf(
        objectOf({
          author_archetype: PRIMITIVE,
          id: PRIMITIVE,
          priority: PRIMITIVE,
          summary: PRIMITIVE,
          topic: PRIMITIVE,
          turn_recorded: PRIMITIVE
        })
      )
    },
    { nullable: ["active_standing_directives"] }
  )
);

/** Allowlist descriptor for `RetryErrorFeedback`. */
export const RETRY_FEEDBACK_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf(
    {
      errors: arrayOf(
        objectOf({
          code: PRIMITIVE,
          path: PRIMITIVE,
          summary: PRIMITIVE
        })
      ),
      major_power_id: PRIMITIVE,
      phase: PRIMITIVE,
      role_id: PRIMITIVE,
      side_id: PRIMITIVE,
      theater_command_id: PRIMITIVE,
      turn: PRIMITIVE
    },
    { nullable: ["theater_command_id"] }
  )
);

/** Allowlist descriptor for `StrategicMemoryNoteInput`. */
const STRATEGIC_NOTE_INPUT_ALLOWLIST = objectOf({
  priority: PRIMITIVE,
  summary: PRIMITIVE,
  topic: PRIMITIVE
});

/** Allowlist descriptor for `StrategicMemoryUpdateInput` (excluding `roleTopology`, validated separately). */
export const STRATEGIC_MEMORY_UPDATE_ALLOWLIST: ProtocolAllowlistNode = deepFreeze(
  objectOf(
    {
      highCommandDirectives: STANDING_DIRECTIVES_INPUT_ALLOWLIST,
      major_power_id: PRIMITIVE,
      roleTopology: objectOf({
        major_powers: recordOf(
          objectOf({
            command_tree: recordOf(
              objectOf(
                {
                  children: arrayOf(PRIMITIVE),
                  kind: PRIMITIVE,
                  parent: PRIMITIVE
                },
                { nullable: ["parent"], optional: ["parent"] }
              )
            ),
            national_high_command: PRIMITIVE,
            roles: recordOf(
              objectOf({
                archetype: PRIMITIVE,
                command_node_id: PRIMITIVE
              })
            ),
            side_id: PRIMITIVE
          })
        ),
        staff_cycle: arrayOf(
          objectOf({
            phase: PRIMITIVE,
            roles: arrayOf(PRIMITIVE),
            stage_id: PRIMITIVE
          })
        )
      }),
      side_id: PRIMITIVE,
      standingDirectives: STANDING_DIRECTIVES_SNAPSHOT_ALLOWLIST,
      strategicNotes: arrayOf(
        objectOf({
          author_archetype: PRIMITIVE,
          note: STRATEGIC_NOTE_INPUT_ALLOWLIST
        })
      ),
      turn: PRIMITIVE
    },
    {
      optional: [
        "highCommandDirectives",
        "roleTopology",
        "standingDirectives",
        "strategicNotes"
      ]
    }
  )
);

/**
 * Returns Cut 6's frozen recursive production allowlist audit tables for the five
 * `@open-hex/protocol-types` input DTOs used by `CINV-2` prompt and view hygiene checks.
 *
 * @returns Deep-frozen record keyed by `ProtocolInputDtoName` matching the canonical schema key sets.
 */
export function getProtocolInputAllowlistTables(): Readonly<
  Record<ProtocolInputDtoName, ProtocolAllowlistNode>
> {
  return PROTOCOL_INPUT_ALLOWLIST_TABLES;
}
