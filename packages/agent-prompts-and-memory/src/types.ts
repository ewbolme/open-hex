/**
 * Public TypeScript contracts, DTO wrappers, dual-layer memory models, and
 * configuration interfaces for `@open-hex/agent-prompts-and-memory` (`design.md` §2.2.3–§2.2.6).
 */

import type {
  CombatReportLog,
  CommandNodeId,
  FowView,
  HexCoord,
  MajorPowerId,
  MemoryBankKind,
  NationId,
  OperationalPosture,
  RoleArchetype,
  RoleId,
  RoleTopology,
  SideId,
  StaffStagePhase,
  Stage2aDeltaSummary,
  StageId,
  TheaterFowSlice,
  TheaterPlanBundle,
  TurnAction,
  TurnEventLog,
  UnitTypeId,
  ValidationErrorCode
} from "@open-hex/protocol-types";

/** Flat machine-readable error code union returned by fallible library entrypoints. */
export type PromptMemoryErrorCode =
  | "ABI_VERSION_MISMATCH"
  | "PAYLOAD_TOO_LARGE"
  | "STAGE1_REPORT_TOO_LARGE"
  | "INVALID_JSON"
  | "SCHEMA_VALIDATION_FAILED"
  | "UNKNOWN_ROLE_OR_POWER"
  | "INVALID_STAFF_STAGE"
  | "INVALID_ACTION_PARTITION"
  | "INTELLIGENCE_ACTION_FORBIDDEN"
  | "DISALLOWED_ACTION_FOR_ROLE"
  | "SUBTREE_OWNERSHIP_VIOLATION"
  | "CROSS_FACTION_ISOLATION_VIOLATION"
  | "TAINTED_GROUND_TRUTH_FIELD"
  | "INCOMPATIBLE_MEMORY_SCHEMA_VERSION"
  | "MEMORY_DIGEST_MISMATCH"
  | "MEMORY_PAYLOAD_TOO_LARGE"
  | "MEMORY_SCOPE_MISMATCH"
  | "PROMPT_BUDGET_INSUFFICIENT"
  | "INVALID_CONFIGURATION";

/** Non-reflecting `FowView`-only validation diagnostic safe to feed into retry prompts. */
export interface PromptMemoryErrorDetail {
  readonly path: string;
  readonly code: string;
  readonly summary: string;
}

/** Structured error payload returned on `ok: false` results. */
export interface PromptMemoryError {
  readonly code: PromptMemoryErrorCode;
  readonly message: string;
  readonly details: readonly PromptMemoryErrorDetail[];
}

/** Discriminated result union returned by all fallible Cut 6 entrypoints. */
export type PromptMemoryResult<Value> =
  | { readonly ok: true; readonly value: Value }
  | { readonly ok: false; readonly error: PromptMemoryError };

/** Authoritative or projected JSON Schema object node. */
export type JsonSchemaObject = { readonly [keyword: string]: unknown };

/** Theater operational status rating emitted by Stage 1 staff reports. */
export type SectorStatus = "advancing" | "holding" | "pressured" | "critical" | "inactive";

/** Stage 1 (`report` / `theater_branch_commander`) structured LLM output DTO. */
export interface TheaterStaffReportOutput {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly theater_command_id: CommandNodeId;
  readonly role_id: RoleId;
  readonly turn: number;
  readonly sector_status: SectorStatus;
  readonly frontline_assessment: string;
  readonly logistics_and_supply_summary: string;
  readonly enemy_activity_summary: string;
  readonly recommended_priorities: readonly string[];
  readonly resource_requests: readonly string[];
}

/** Confidence band for an intelligence office enemy whereabouts estimate. */
export type EstimatedWhereaboutsConfidence = "low" | "medium" | "high";

/** Intelligence office estimate of an unspotted or moving enemy formation's location. */
export interface EstimatedWhereaboutsEntry {
  readonly entity_label: string;
  readonly estimated_region: string;
  readonly estimated_hex: HexCoord | null;
  readonly confidence: EstimatedWhereaboutsConfidence;
  readonly rationale: string;
}

/** Threat and strategic-importance severity level for a sector assessment. */
export type SectorSeverityLevel = "low" | "moderate" | "high" | "critical";

/** Intelligence office qualitative assessment of a geographic sector. */
export interface SectorAssessmentEntry {
  readonly sector_id: string;
  readonly threat_level: SectorSeverityLevel;
  readonly strategic_importance: SectorSeverityLevel;
  readonly assessment: string;
}

/** Theater-scoped intelligence brief handed to a Stage 3 theater commander. */
export interface TheaterSectorBrief {
  readonly theater_command_id: CommandNodeId;
  readonly threat_summary: string;
  readonly priority_targets: readonly string[];
  readonly suspected_enemy_intent: string;
}

/** Stage 2 (`strategic` / `intelligence_office`) strictly read-only structured LLM output DTO. */
export interface IntelligenceOfficeOutput {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly role_id: RoleId;
  readonly turn: number;
  readonly strategic_intel_summary: string;
  readonly estimated_enemy_spare_resources: string;
  readonly inferred_enemy_priorities: readonly string[];
  readonly estimated_whereabouts: readonly EstimatedWhereaboutsEntry[];
  readonly sector_assessments: readonly SectorAssessmentEntry[];
  readonly sector_briefs: readonly TheaterSectorBrief[];
}

/** Author-supplied strategic memory note emitted by Civilian Leadership or High Command. */
export interface StrategicMemoryNoteInput {
  readonly topic: string;
  readonly priority: number;
  readonly summary: string;
}

/** Stage 2 (`strategic` / `civilian_leadership`) structured LLM output DTO. */
export interface CivilianLeadershipOutput {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly role_id: RoleId;
  readonly turn: number;
  readonly strategic_actions: readonly TurnAction[];
  readonly policy_summary: string;
  readonly industrial_outlook: string;
  readonly strategic_notes: readonly StrategicMemoryNoteInput[];
}

/** High Command standing directive entry targeting one active `TheaterBranchCommand`. */
export interface TheaterDirectiveEntry {
  readonly theater_command_id: CommandNodeId;
  readonly posture_guidance: OperationalPosture;
  readonly priority: number;
  readonly objectives_summary: string;
  readonly constraints: readonly string[];
}

/** Standing directives payload authored by High Command in Stage 2. */
export interface StandingDirectivesInput {
  readonly national_intent: string;
  readonly theater_directives: readonly TheaterDirectiveEntry[];
}

/** Stage 2 (`strategic` / `high_command`) structured LLM output DTO. */
export interface HighCommandOutput {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly role_id: RoleId;
  readonly turn: number;
  readonly strategic_actions: readonly TurnAction[];
  readonly standing_directives: StandingDirectivesInput;
  readonly strategic_notes: readonly StrategicMemoryNoteInput[];
}

/** Stage 3 (`operational` / `theater_branch_commander`) structured LLM output DTO. */
export interface TheaterOperationalOutput {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly theater_command_id: CommandNodeId;
  readonly role_id: RoleId;
  readonly turn: number;
  readonly plan_bundle: TheaterPlanBundle;
  readonly commander_summary: string | null;
}

/** Composite entity category key for `IntelMemoryBank.sightings`. */
export type SightingEntityKind =
  | "ground_unit"
  | "task_force"
  | "air_wing"
  | "port_ship"
  | "field_hq";

/** Code-tracked enemy sighting ledger record derived strictly from committed `FowView` snapshots. */
export interface SightingLedgerEntry {
  readonly entity_kind: SightingEntityKind;
  readonly entity_id: string;
  readonly owner_nation: NationId;
  readonly unit_type_id: UnitTypeId | null;
  readonly ship_count: number | null;
  readonly last_seen_hex: HexCoord;
  readonly first_seen_turn: number;
  readonly last_seen_turn: number;
  readonly strength_bps: number | null;
  readonly entrenchment: number | null;
  readonly priority_score: number;
}

/** Separable LLM-writable analytical intelligence layer inside `IntelMemoryBank`. */
export interface IntelAnalyticalLayer {
  readonly last_analytical_turn: number;
  readonly strategic_intel_summary: string;
  readonly estimated_enemy_spare_resources: string;
  readonly inferred_enemy_priorities: readonly string[];
  readonly estimated_whereabouts: readonly EstimatedWhereaboutsEntry[];
  readonly sector_assessments: readonly SectorAssessmentEntry[];
  readonly sector_briefs: readonly TheaterSectorBrief[];
}

/** Dual-layer persistent intelligence memory bank (`bank_kind: "intel"`). */
export interface IntelMemoryBank {
  readonly bank_kind: "intel";
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly last_updated_turn: number;
  readonly last_sightings_sync_turn: number;
  readonly sightings: readonly SightingLedgerEntry[];
  readonly analytical: IntelAnalyticalLayer;
}

/** Provenance tag for a persisted standing directives snapshot. */
export type StandingDirectivesSource =
  | "high_command"
  | "carried_forward"
  | "fallback_synthesized";

/** Faction-scoped snapshot of active or archived national standing directives. */
export interface StandingDirectivesSnapshot {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly turn: number;
  readonly source: StandingDirectivesSource;
  readonly fallback_reason: string | null;
  readonly national_intent: string;
  readonly theater_directives: readonly TheaterDirectiveEntry[];
}

/** Author role archetype permitted to record persistent strategic memory notes. */
export type StrategicNoteAuthorArchetype = "civilian_leadership" | "high_command";

/** Persisted strategic memory note with deterministic SHA-256-derived identifier. */
export interface StrategicMemoryNote {
  readonly id: string;
  readonly turn_recorded: number;
  readonly author_archetype: StrategicNoteAuthorArchetype;
  readonly topic: string;
  readonly priority: number;
  readonly summary: string;
}

/** Persistent strategic memory bank (`bank_kind: "strategic"`). */
export interface StrategicMemoryBank {
  readonly bank_kind: "strategic";
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly last_updated_turn: number;
  readonly active_standing_directives: StandingDirectivesSnapshot | null;
  readonly directive_history: readonly StandingDirectivesSnapshot[];
  readonly strategic_notes: readonly StrategicMemoryNote[];
}

/** Legal 14-kind Stage 2 strategic `TurnAction` catalog (`"domain:kind"`). */
export type Stage2ActionKind =
  | "economy:convert_civilian_factory"
  | "economy:build_military_factory"
  | "economy:develop_mine"
  | "economy:repair_infra"
  | "economy:invest_research"
  | "economy:queue_production"
  | "economy:reinforce_ground_unit"
  | "economy:repair_port_ship"
  | "economy:reinforce_air_wing"
  | "economy:refit_entity"
  | "campaign:declare_war"
  | "campaign:influence_minor"
  | "campaign:respond_decision"
  | "ground:reassign_command";

/** Mapping from every `RoleArchetype` to its assigned Stage 2 strategic action kinds. */
export type Stage2ActionPartition = Readonly<Record<RoleArchetype, readonly Stage2ActionKind[]>>;

/** Validated pairwise write-disjoint Stage 2 action partition with reverse lookup index. */
export interface ValidatedStage2ActionPartition {
  readonly byArchetype: Readonly<Record<RoleArchetype, readonly Stage2ActionKind[]>>;
  readonly ownerByActionKind: Readonly<
    Record<Stage2ActionKind, "civilian_leadership" | "high_command">
  >;
}

/** Resolved active staff seat within a sequential staff-cycle wave. */
export interface ResolvedStaffSeat {
  readonly roleId: RoleId;
  readonly archetype: RoleArchetype;
  readonly commandNodeId: CommandNodeId;
  readonly allowedStage2Actions: readonly Stage2ActionKind[];
}

/** Resolved sequential wave within a major power's staff cycle. */
export interface ResolvedStaffStage {
  readonly stageId: StageId;
  readonly phase: StaffStagePhase;
  readonly seats: readonly ResolvedStaffSeat[];
}

/** Validated topology-generic staff-cycle execution plan for a single major power. */
export interface ResolvedStaffCyclePlan {
  readonly majorPowerId: MajorPowerId;
  readonly sideId: SideId;
  readonly nationalHighCommandId: CommandNodeId;
  readonly stages: readonly ResolvedStaffStage[];
  readonly partition: ValidatedStage2ActionPartition;
}

/** Token budgeting, schema embedding, and Stage 1 report byte-cap configuration. */
export interface PromptBudgetConfig {
  readonly maxPromptTokens?: number;
  readonly retryReserveTokens?: number;
  readonly schemaInPrompt?: "omit" | "compact";
  readonly maxStage1ReportBytes?: number;
  readonly maxStage1ReportsTotalBytes?: number;
  readonly frontlineDistanceHexes?: number;
  readonly estimateTokens?: (text: string) => number;
}

/** Bucket names that may undergo deterministic truncation during prompt packing. */
export type TruncatablePromptBucket = "bucket2" | "bucket3" | "bucket4" | "retryFeedback";

/** Token usage and truncation report produced alongside an `AssembledPrompt`. */
export interface PromptBudgetReport {
  readonly maxPromptTokens: number;
  readonly retryReserveTokens: number;
  readonly estimatedStaticPrefixTokens: number;
  readonly estimatedDynamicTokens: number;
  readonly estimatedTotalTokens: number;
  readonly bucketTokens: {
    readonly bucket1: number;
    readonly bucket2: number;
    readonly bucket3: number;
    readonly bucket4: number;
    readonly retryFeedback: number;
  };
  readonly truncatedBuckets: readonly TruncatablePromptBucket[];
}

/** Single structured validation or engine error item relayed into retry feedback. */
export interface RetryErrorItem {
  readonly code: PromptMemoryErrorCode | ValidationErrorCode;
  readonly path: string;
  readonly summary: string;
}

/** Seat-scoped retry error feedback appended strictly at the tail of `dynamicContext`. */
export interface RetryErrorFeedback {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly role_id: RoleId;
  readonly turn: number;
  readonly phase: StaffStagePhase;
  readonly theater_command_id: CommandNodeId | null;
  readonly errors: readonly RetryErrorItem[];
}

/** Faction- and turn-scoped wrapper around a Stage 3 theater intelligence brief. */
export interface ScopedTheaterSectorBrief {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly turn: number;
  readonly brief: TheaterSectorBrief;
}

/** Unified input contract for `buildRolePrompt` and typed phase prompt builders. */
export interface BuildRolePromptInput {
  readonly roleTopology: RoleTopology;
  readonly majorPowerId: MajorPowerId;
  readonly roleId: RoleId;
  readonly stageId: StageId;
  readonly fowView?: FowView;
  readonly theaterSlice?: TheaterFowSlice;
  readonly stage1Reports?: readonly TheaterStaffReportOutput[];
  readonly intelligenceOutput?: IntelligenceOfficeOutput | null;
  readonly sectorBrief?: ScopedTheaterSectorBrief | null;
  readonly standingDirectives?: StandingDirectivesSnapshot | null;
  readonly intelBank?: IntelMemoryBank | null;
  readonly strategicBank?: StrategicMemoryBank | null;
  readonly priorStage2Delta?: Stage2aDeltaSummary | null;
  readonly turnEventLog?: TurnEventLog | null;
  readonly combatReportLog?: CombatReportLog | null;
  readonly retryFeedback?: RetryErrorFeedback | null;
  readonly actionPartition?: Stage2ActionPartition;
  readonly budgetConfig?: PromptBudgetConfig;
}

/** Static-prefix-first assembled prompt paired with local and provider output schemas. */
export interface AssembledPrompt {
  readonly staticPrefix: string;
  readonly dynamicContext: string;
  readonly outputSchema: JsonSchemaObject;
  readonly providerOutputSchema: JsonSchemaObject;
  readonly budgetReport: PromptBudgetReport;
}

/** Expected faction, power, theater, role, and turn scope for theater-level parsers. */
export interface TheaterRoleScope {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly theater_command_id: CommandNodeId;
  readonly role_id: RoleId;
  readonly turn: number;
}

/** Expected faction, power, role, and turn scope for national-level parsers. */
export interface NationalRoleScope {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly role_id: RoleId;
  readonly turn: number;
}

/** Expected scope for Stage 2 strategic action-emitting parsers. */
export interface StrategicRoleScope extends NationalRoleScope {
  readonly archetype: "civilian_leadership" | "high_command";
}

/** Optional Stage 1 theater staff report byte-size configuration. */
export interface ReportLimitsConfig {
  readonly maxStage1ReportBytes?: number;
}

/** Translated Stage 2 strategic output embedding validated canonical `TurnAction`s. */
export interface TranslatedStage2Output {
  readonly archetype: "civilian_leadership" | "high_command";
  readonly actions: readonly TurnAction[];
  readonly summary: string;
  readonly industrialOutlook?: string;
  readonly standingDirectives?: StandingDirectivesInput;
  readonly strategicNotes: readonly StrategicMemoryNoteInput[];
}

/** Context required to parse and subtree-validate a Stage 3 `TheaterOperationalOutput`. */
export interface Stage3ValidationContext {
  readonly roleTopology: RoleTopology;
  readonly expectedScope: TheaterRoleScope;
  readonly fowView?: FowView;
  readonly theaterSlice?: TheaterFowSlice;
  readonly mapBounds?: { readonly map_width: number; readonly map_height: number };
}

/** Compaction limits, staleness thresholds, and byte budgets for memory operations. */
export interface MemoryCompactionConfig {
  readonly maxIntelBankBytes?: number;
  readonly maxIntelSightingsBytes?: number;
  readonly maxIntelAnalyticalBytes?: number;
  readonly maxStrategicBankBytes?: number;
  readonly maxSightingEntries?: number;
  readonly maxAnalyticalEntries?: number;
  readonly maxStrategicEntries?: number;
  readonly maxDirectiveHistoryEntries?: number;
  readonly maxEntryTextBytes?: number;
  readonly maxSightingStalenessTurns?: number;
  readonly frontlineDistanceHexes?: number;
}

/** Update payload for `applyStrategicMemoryUpdate`. */
export interface StrategicMemoryUpdateInput {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly turn: number;
  readonly roleTopology?: RoleTopology;
  readonly standingDirectives?: StandingDirectivesSnapshot;
  readonly highCommandDirectives?: StandingDirectivesInput;
  readonly strategicNotes?: readonly {
    readonly author_archetype: StrategicNoteAuthorArchetype;
    readonly note: StrategicMemoryNoteInput;
  }[];
}

/** Expected faction, power, bank kind, and optional monotonic turn ceiling for unsealing. */
export interface MemoryEnvelopeScope<Kind extends MemoryBankKind = MemoryBankKind> {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly bank_kind: Kind;
  readonly maxTurn?: number;
}

/** Names of the 5 `@open-hex/protocol-types` input DTOs audited by Cut 6's allowlist tables. */
export type ProtocolInputDtoName =
  | "FowView"
  | "TheaterFowSlice"
  | "TurnEventLog"
  | "CombatReportLog"
  | "Stage2aDeltaSummary";

/** Recursive structural descriptor representing Cut 6's production input allowlist tables. */
export type ProtocolAllowlistNode =
  | { readonly kind: "primitive" }
  | { readonly kind: "array"; readonly items: ProtocolAllowlistNode }
  | { readonly kind: "record"; readonly values: ProtocolAllowlistNode }
  | {
      readonly kind: "object";
      readonly properties: Readonly<Record<string, ProtocolAllowlistNode>>;
    }
  | {
      readonly kind: "tagged_union";
      readonly discriminator: string;
      readonly variants: Readonly<
        Record<string, Readonly<Record<string, ProtocolAllowlistNode>>>
      >;
    };
