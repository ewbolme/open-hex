/**
 * Normative limits, defaults, and protocol ABI re-export for
 * `@open-hex/agent-prompts-and-memory` (`design.md` §2.2.1–§2.2.2).
 */

export { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";

/** Exact supported `MemoryEnvelope.memory_schema_version` matching `sim_core`. */
export const MEMORY_SCHEMA_VERSION = "1.0" as const;

/** Hard UTF-8 byte ceiling on `MemoryEnvelope.payload_utf8` (4 MiB). */
export const MAX_MEMORY_PAYLOAD_BYTES = 4_194_304;

/** Pre-`JSON.parse` UTF-8 byte ceiling across all Stage 1–3 `parse*` entrypoints (256 KiB). */
export const MAX_RAW_LLM_OUTPUT_BYTES = 262_144;

/** Maximum nesting depth across Draft 2020-12 validation, allowlist auditing, and serialization. */
export const MAX_JSON_DEPTH = 32;

/** Hard `maxItems` bound on `strategic_actions` per Stage 2 strategic role output. */
export const MAX_STAGE2_ACTIONS_PER_ROLE = 64;

/** Maximum sequential waves permitted in `RoleTopology.staff_cycle`. */
export const MAX_STAFF_STAGES = 16;

/** Maximum `TheaterBranchCommand` nodes permitted per major power. */
export const MAX_THEATERS_PER_POWER = 32;

/** Default compacted per-bank UTF-8 byte cap for `IntelMemoryBank` (64 KiB). */
export const DEFAULT_MAX_INTEL_BANK_BYTES = 65_536;

/** Default disjoint Layer 1 (`sightings`) UTF-8 byte cap within `IntelMemoryBank` (32 KiB). */
export const DEFAULT_MAX_INTEL_SIGHTINGS_BYTES = 32_768;

/** Default disjoint Layer 2 (`analytical`) UTF-8 byte cap within `IntelMemoryBank` (30 KiB). */
export const DEFAULT_MAX_INTEL_ANALYTICAL_BYTES = 30_720;

/** Mandatory metadata and JSON framing reserve inside `IntelMemoryBank` (2 KiB). */
export const INTEL_BANK_FRAMING_RESERVE_BYTES = 2_048;

/** Default compacted per-bank UTF-8 byte cap for `StrategicMemoryBank` (64 KiB). */
export const DEFAULT_MAX_STRATEGIC_BANK_BYTES = 65_536;

/** Minimum `MemoryCompactionConfig.maxIntelSightingsBytes` floor. */
export const MIN_INTEL_SIGHTINGS_BYTES = 256;

/** Minimum `MemoryCompactionConfig.maxIntelAnalyticalBytes` floor. */
export const MIN_INTEL_ANALYTICAL_BYTES = 512;

/** Minimum `MemoryCompactionConfig.maxStrategicBankBytes` floor guaranteeing compaction termination. */
export const MIN_STRATEGIC_BANK_BYTES = 8_192;

/** Default maximum entries in `IntelMemoryBank.sightings`. */
export const DEFAULT_MAX_SIGHTING_ENTRIES = 256;

/** Default maximum entries per analytical array inside `IntelMemoryBank.analytical`. */
export const DEFAULT_MAX_ANALYTICAL_ENTRIES = 64;

/** Default maximum entries in `StrategicMemoryBank.strategic_notes`. */
export const DEFAULT_MAX_STRATEGIC_ENTRIES = 64;

/** Default maximum archived standing directive snapshots in `StrategicMemoryBank.directive_history`. */
export const DEFAULT_MAX_DIRECTIVE_HISTORY_ENTRIES = 8;

/** Default maximum UTF-8 byte length per single free-text memory entry or scalar narrative field. */
export const DEFAULT_MAX_ENTRY_TEXT_BYTES = 1_024;

/** Default maximum UTF-8 byte cap per serialized Stage 1 theater staff report. */
export const DEFAULT_MAX_STAGE1_REPORT_BYTES = 4_096;

/** Default combined UTF-8 byte cap for all Stage 1 reports injected into a Stage 2 prompt. */
export const DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES = 16_384;

/** Default per-role `maxPromptTokens` ceiling when no override is supplied. */
export const DEFAULT_MAX_PROMPT_TOKENS = 16_384;

/** Default fixed retry-feedback token headroom reserved upfront on Attempt 1 and retries. */
export const DEFAULT_RETRY_RESERVE_TOKENS = 512;

/** Default turn-age threshold beyond which stale sightings are pruned during sync. */
export const DEFAULT_MAX_SIGHTING_STALENESS_TURNS = 12;

/** Hex-distance threshold classifying units and spotted contacts as frontline/engaged. */
export const DEFAULT_FRONTLINE_DISTANCE_HEXES = 3;

/** Maximum objectives/directives/missions per Stage 3 sub-plan, mirrored from `tactical_executor`. */
export const MAX_PLAN_OBJECTIVES = 128;

/** Maximum waypoints per `advance_axis` objective, mirrored from `tactical_executor`. */
export const MAX_WAYPOINTS_PER_OBJECTIVE = 64;

/** Maximum assigned units per ground objective, mirrored from `tactical_executor`. */
export const MAX_ASSIGNED_UNITS_PER_OBJECTIVE = 256;

/** Maximum ships per `assemble_fleet` mission, mirrored from `tactical_executor`. */
export const MAX_SHIPS_PER_FLEET = 128;

/** Maximum UTF-8 bytes per Stage 3 sub-plan `notes` field, mirrored from `tactical_executor`. */
export const MAX_PLAN_NOTES_BYTES = 2_048;
