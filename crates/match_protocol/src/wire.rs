//! Strict `serde` wire DTOs for framed `SaveContainer` headers, `PbemTurnBundle` deltas,
//! `ProtocolReplayStep` records, staff dispatches, provenance, and crate-internal save body
//! structures (`G-2`, `G-3`, `G-4`, `INV-4`).

use serde::{Deserialize, Serialize};
use sim_core::{
    DigestHex, MajorPowerId, MemoryBankKind, MemoryEnvelope, PlayableSide, RoleId,
    ScenarioBundleHash, SideId, StageId, TurnAction, WorldDynamicState, WorldStateHash,
};
use turn_engine::ReplayStep;

/// Strict crate-owned `serde` wire enum mirroring [`turn_engine::ReplayStep`] with pinned
/// `kind`-tagged JSON objects and empty-object struct payloads on zero-argument variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProtocolReplayStep {
    /// Enters `TurnExecutionStage::Stage2Strategic`.
    BeginStage2 {},
    /// Exits `TurnExecutionStage::Stage2Strategic` into `TurnExecutionStage::LiveExecution`.
    FinishStage2 {},
    /// Applies one domain [`TurnAction`].
    ApplyAction {
        /// Authoritative domain action payload.
        action: TurnAction,
    },
    /// Completes the active major power's turn.
    EndTurn {},
}

impl From<ReplayStep> for ProtocolReplayStep {
    fn from(step: ReplayStep) -> Self {
        match step {
            ReplayStep::BeginStage2 => Self::BeginStage2 {},
            ReplayStep::FinishStage2 => Self::FinishStage2 {},
            ReplayStep::Action(action) => Self::ApplyAction { action },
            ReplayStep::EndTurn => Self::EndTurn {},
        }
    }
}

impl From<ProtocolReplayStep> for ReplayStep {
    fn from(step: ProtocolReplayStep) -> Self {
        match step {
            ProtocolReplayStep::BeginStage2 {} => Self::BeginStage2,
            ProtocolReplayStep::FinishStage2 {} => Self::FinishStage2,
            ProtocolReplayStep::ApplyAction { action } => Self::Action(action),
            ProtocolReplayStep::EndTurn {} => Self::EndTurn,
        }
    }
}

/// Uncompressed `O(1)`-inspectable metadata header framing every `OHSV` save container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveHeader {
    /// Exact scenario schema version (`sim_core::SCHEMA_VERSION`).
    pub schema_version: String,
    /// Exact match protocol version (`crate::PROTOCOL_VERSION`).
    pub protocol_version: String,
    /// Exact ruleset version (`sim_core::RULESET_VERSION`).
    pub ruleset_version: String,
    /// Exact canonical hash version (`sim_core::CANONICAL_HASH_VERSION`).
    pub canonical_hash_version: String,
    /// Exact `sim_core::MEMORY_SCHEMA_VERSION` iff `memory_envelope_count > 0`, else `None`.
    pub memory_schema_version: Option<String>,
    /// Canonical SHA-256 digest of the bound `StaticScenario`.
    pub scenario_bundle_hash: ScenarioBundleHash,
    /// Match identifier obeying `^[A-Za-z0-9._-]{1,128}$`.
    pub match_id: String,
    /// Deterministic match PRNG seed encoded as 16 lowercase hexadecimal characters.
    pub match_seed: String,
    /// Count of sealed power turns (`0` before the first turn seal).
    pub turn_seq: u32,
    /// Latest sealed turn's idempotency key (`None` iff `turn_seq == 0`).
    pub idempotency_key: Option<String>,
    /// Canonical Turn-0 post-init `WorldStateHash`.
    pub initial_state_hash: WorldStateHash,
    /// Canonical `WorldStateHash` at `turn_seq` (equals `initial_state_hash` at `turn_seq == 0`).
    pub latest_state_hash: WorldStateHash,
    /// Latest domain-tagged SHA-256 hash-chain link (equals genesis chain hash at `turn_seq == 0`).
    pub latest_chain_hash: DigestHex,
    /// SHA-256 digest of the raw compressed `SaveBody` bytes.
    pub body_sha256: DigestHex,
    /// Number of retained checkpoints in `SaveBody` (`1` at Turn 0, `2..=16` thereafter).
    pub retained_checkpoint_count: u32,
    /// Number of retained staff dispatch records in `SaveBody` (`0` at Turn 0, `<= 256`).
    pub retained_dispatch_count: u32,
    /// Number of retained verified `sim_core::MemoryEnvelope` entries in `SaveBody`.
    pub memory_envelope_count: u32,
    /// Permanent campaign victor at `turn_seq`, if declared.
    pub victor: Option<PlayableSide>,
}

/// One sealed power turn persisted in `SaveBody::turn_records`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommittedTurnRecord {
    /// 1-based sealed power-turn sequence number.
    pub turn_seq: u32,
    /// 1-based game-wide campaign calendar turn on which this power turn executed.
    pub campaign_turn: u32,
    /// Playable faction side that owned this sealed power turn.
    pub active_side: PlayableSide,
    /// Major power that owned this sealed power turn.
    pub active_power: MajorPowerId,
    /// Caller-supplied idempotency key obeying `^[A-Za-z0-9._:/-]{1,128}$`.
    pub idempotency_key: String,
    /// `WorldStateHash` immediately before this power turn began.
    pub prev_state_hash: WorldStateHash,
    /// `WorldStateHash` immediately after this power turn sealed.
    pub post_state_hash: WorldStateHash,
    /// Preceding domain-tagged hash-chain link (`turn_seq - 1`).
    pub prev_chain_hash: DigestHex,
    /// Domain-tagged hash-chain link computed over this turn's metadata and `steps`.
    pub chain_hash: DigestHex,
    /// Non-empty sequence of replay steps (trailing `EndTurn` unless terminal victory omits it).
    pub steps: Vec<ProtocolReplayStep>,
}

/// Non-secret LLM/AI dispatch execution provenance aligned with Cut 7 `RoleDispatchRecord`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchProvenance {
    /// Non-secret provider identifier (capped at `MAX_PROVIDER_OR_MODEL_ID_BYTES`).
    pub provider_id: String,
    /// Non-secret model identifier (capped at `MAX_PROVIDER_OR_MODEL_ID_BYTES`).
    pub model_id: String,
    /// SHA-256 digest of the static prompt template.
    pub prompt_static_hash: DigestHex,
    /// SHA-256 digest of the structured output schema.
    pub schema_hash: DigestHex,
    /// Prompt input token count.
    pub input_tokens: u32,
    /// Generated output token count.
    pub output_tokens: u32,
    /// Prompt-cached input token count.
    pub cached_input_tokens: u32,
    /// Number of dispatch attempts performed.
    pub attempts: u32,
    /// Whether deterministic fallback execution was triggered.
    pub fallback_used: bool,
    /// Optional non-secret fallback cause token (capped at `MAX_FALLBACK_CAUSE_BYTES`).
    pub fallback_cause: Option<String>,
}

/// Sliding-window non-secret staff dispatch record persisted inside `SaveBody`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffDispatchRecord {
    /// Strictly ascending monotonic dispatch sequence identifier.
    pub sequence: u32,
    /// 1-based sealed or open power-turn sequence number (`>= 1`).
    pub turn_seq: u32,
    /// 1-based campaign calendar turn matching the attributed power turn.
    pub campaign_turn: u32,
    /// Immutable faction side owning `major_power_id`.
    pub side_id: SideId,
    /// Major power attributed to this dispatch.
    pub major_power_id: MajorPowerId,
    /// Self-validating command-staff role slug.
    pub role_id: RoleId,
    /// Self-validating staff-cycle stage slug.
    pub stage_id: StageId,
    /// Non-secret dispatch summary text (capped at `MAX_DISPATCH_TEXT_BYTES`).
    pub summary_text: String,
    /// Non-secret execution provenance metadata.
    pub provenance: DispatchProvenance,
}

/// Strictly versioned header for a single-turn relay-ready `PBEM` delta bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PbemTurnBundleHeader {
    /// Exact scenario schema version (`sim_core::SCHEMA_VERSION`).
    pub schema_version: String,
    /// Exact match protocol version (`crate::PROTOCOL_VERSION`).
    pub protocol_version: String,
    /// Exact ruleset version (`sim_core::RULESET_VERSION`).
    pub ruleset_version: String,
    /// Exact canonical hash version (`sim_core::CANONICAL_HASH_VERSION`).
    pub canonical_hash_version: String,
    /// Canonical SHA-256 digest of the bound `StaticScenario`.
    pub scenario_bundle_hash: ScenarioBundleHash,
    /// Match identifier obeying `^[A-Za-z0-9._-]{1,128}$`.
    pub match_id: String,
    /// 1-based sealed power-turn sequence number.
    pub turn_seq: u32,
    /// 1-based game-wide campaign calendar turn on which this power turn executed.
    pub campaign_turn: u32,
    /// Playable faction side that owned this sealed power turn.
    pub active_side: PlayableSide,
    /// Major power that owned this sealed power turn.
    pub active_power: MajorPowerId,
    /// Caller-supplied idempotency key obeying `^[A-Za-z0-9._:/-]{1,128}$`.
    pub idempotency_key: String,
    /// `WorldStateHash` immediately before this power turn began.
    pub prev_state_hash: WorldStateHash,
    /// `WorldStateHash` immediately after this power turn sealed.
    pub post_state_hash: WorldStateHash,
    /// Preceding domain-tagged hash-chain link (`turn_seq - 1`).
    pub prev_chain_hash: DigestHex,
    /// Domain-tagged hash-chain link computed over this turn's metadata and `steps`.
    pub chain_hash: DigestHex,
}

/// Relay-ready single-turn delta bundle excluding all private faction state (`CINV-2`, `CINV-3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PbemTurnBundle {
    /// Turn metadata, version tags, and cryptographic hash-chain links.
    pub header: PbemTurnBundleHeader,
    /// Non-empty sequence of replay steps for this single power turn.
    pub steps: Vec<ProtocolReplayStep>,
}

/// Result status returned by `MatchSession::import_turn_bundle` and `import_turn_bundle_json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportBundleOutcome {
    /// Next-turn bundle verified, replayed cleanly, and committed to session state.
    Applied,
    /// Duplicate committed bundle matched byte-for-byte and succeeded idempotently.
    AlreadyApplied,
}

/// Accounting metrics for `ReplaySession`'s unified `max_cache_bytes`-bounded LRU keyframe cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayCacheStats {
    /// Current number of cached `WorldDynamicState` keyframes.
    pub entries: u32,
    /// Total canonical UTF-8 JSON bytes accounted for across currently cached keyframes.
    pub cached_bytes: u64,
    /// Configured maximum cache byte ceiling.
    pub max_cache_bytes: u64,
    /// Count of exact-turn keyframe cache hits.
    pub hits: u64,
    /// Count of partial or full action-only replay cache misses.
    pub misses: u64,
}

/// Crate-internal bounded checkpoint snapshot retained inside `SaveBody`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetainedCheckpoint {
    /// Power-turn sequence boundary (`0` or sealed `turn_seq`).
    pub(crate) turn_seq: u32,
    /// Authoritative `WorldStateHash` at `turn_seq`.
    pub(crate) state_hash: WorldStateHash,
    /// Serializable dynamic world snapshot restored via `WorldState::from_checkpoint`.
    pub(crate) dynamic_state: WorldDynamicState,
}

/// Crate-internal Step-8 strict-schema unverified mirror matching `sim_core::MemoryEnvelope`'s 7
/// public fields without eagerly executing `MemoryEnvelope::verify()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnverifiedMemoryEnvelope {
    /// Wire memory schema version string.
    pub(crate) memory_schema_version: String,
    /// Immutable faction side identifier.
    pub(crate) side_id: SideId,
    /// Owning major power identifier.
    pub(crate) major_power_id: MajorPowerId,
    /// Last campaign turn on which this memory bank was updated.
    pub(crate) turn_updated: u32,
    /// Logical memory bank classification (`intel` or `strategic`).
    pub(crate) bank_kind: MemoryBankKind,
    /// Opaque UTF-8 JSON memory payload string.
    pub(crate) payload_utf8: String,
    /// Lowercase 64-char hex SHA-256 over `payload_utf8.as_bytes()`.
    pub(crate) payload_digest: DigestHex,
}

impl UnverifiedMemoryEnvelope {
    /// Constructs a `sim_core::MemoryEnvelope` directly from the 7 verified fields without
    /// re-serializing JSON.
    pub(crate) fn into_memory_envelope(self) -> MemoryEnvelope {
        MemoryEnvelope {
            memory_schema_version: self.memory_schema_version,
            side_id: self.side_id,
            major_power_id: self.major_power_id,
            turn_updated: self.turn_updated,
            bank_kind: self.bank_kind,
            payload_utf8: self.payload_utf8,
            payload_digest: self.payload_digest,
        }
    }
}

impl From<&MemoryEnvelope> for UnverifiedMemoryEnvelope {
    fn from(envelope: &MemoryEnvelope) -> Self {
        Self {
            memory_schema_version: envelope.memory_schema_version.clone(),
            side_id: envelope.side_id.clone(),
            major_power_id: envelope.major_power_id.clone(),
            turn_updated: envelope.turn_updated,
            bank_kind: envelope.bank_kind,
            payload_utf8: envelope.payload_utf8.clone(),
            payload_digest: envelope.payload_digest,
        }
    }
}

/// Crate-internal deflate-compressed payload of an `OHSV` portable save container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveBody {
    /// Contiguous 1-based sealed turn records (`1..=header.turn_seq`).
    pub(crate) turn_records: Vec<CommittedTurnRecord>,
    /// Bounded ascending checkpoints (`1..=16`, always containing `0` and `header.turn_seq`).
    pub(crate) checkpoints: Vec<RetainedCheckpoint>,
    /// Sliding-window retained staff dispatch records (`<= 256`, strictly ascending `sequence`).
    pub(crate) staff_dispatches: Vec<StaffDispatchRecord>,
    /// Flat verified memory envelopes canonically sorted by `(major_power_id, bank_kind)`.
    pub(crate) memory_envelopes: Vec<UnverifiedMemoryEnvelope>,
}
