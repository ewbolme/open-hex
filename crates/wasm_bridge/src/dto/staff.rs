//! Records of the language-model staff that a match keeps (design §2.2.11).

use match_protocol::{DispatchProvenance, StaffDispatchRecord};
use scenario_schema::{MajorPowerId, RoleId, SideId, StageId};
use serde::{Deserialize, Serialize};
use sim_core::{DigestHex, MemoryEnvelope};

use super::render::ViewSourceDto;

/// Where a dispatch came from, as in `match_protocol::DispatchProvenance`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DispatchProvenanceDto {
    /// Identifier of the provider.
    pub provider_id: String,
    /// Identifier of the model.
    pub model_id: String,
    /// Digest of the static part of the prompt.
    pub prompt_static_hash: DigestHex,
    /// Digest of the schema the answer had to fit.
    pub schema_hash: DigestHex,
    /// Tokens sent.
    pub input_tokens: u32,
    /// Tokens received.
    pub output_tokens: u32,
    /// Tokens of the input that were read from a cache.
    pub cached_input_tokens: u32,
    /// Number of attempts.
    pub attempts: u32,
    /// Whether a fallback wrote the orders.
    pub fallback_used: bool,
    /// Why the fallback was used.
    pub fallback_cause: Option<String>,
}

impl From<DispatchProvenanceDto> for DispatchProvenance {
    fn from(provenance: DispatchProvenanceDto) -> Self {
        Self {
            provider_id: provenance.provider_id,
            model_id: provenance.model_id,
            prompt_static_hash: provenance.prompt_static_hash,
            schema_hash: provenance.schema_hash,
            input_tokens: provenance.input_tokens,
            output_tokens: provenance.output_tokens,
            cached_input_tokens: provenance.cached_input_tokens,
            attempts: provenance.attempts,
            fallback_used: provenance.fallback_used,
            fallback_cause: provenance.fallback_cause,
        }
    }
}

impl From<&DispatchProvenance> for DispatchProvenanceDto {
    fn from(provenance: &DispatchProvenance) -> Self {
        Self {
            provider_id: provenance.provider_id.clone(),
            model_id: provenance.model_id.clone(),
            prompt_static_hash: provenance.prompt_static_hash,
            schema_hash: provenance.schema_hash,
            input_tokens: provenance.input_tokens,
            output_tokens: provenance.output_tokens,
            cached_input_tokens: provenance.cached_input_tokens,
            attempts: provenance.attempts,
            fallback_used: provenance.fallback_used,
            fallback_cause: provenance.fallback_cause.clone(),
        }
    }
}

/// `StaffDispatchDto` of design §2.7.1: the fields of `match_protocol::StaffDispatchRecord`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct StaffDispatchDto {
    /// Position of the record in the match, from 1.
    pub sequence: u32,
    /// Number of the power turn it belongs to.
    pub turn_seq: u32,
    /// The round it belongs to.
    pub campaign_turn: u32,
    /// The side of the staff.
    pub side_id: SideId,
    /// The power of the staff.
    pub major_power_id: MajorPowerId,
    /// The role that wrote it.
    pub role_id: RoleId,
    /// The stage of the staff cycle.
    pub stage_id: StageId,
    /// The redacted summary.
    pub summary_text: String,
    /// Where it came from.
    pub provenance: DispatchProvenanceDto,
}

impl From<&StaffDispatchRecord> for StaffDispatchDto {
    fn from(record: &StaffDispatchRecord) -> Self {
        Self {
            sequence: record.sequence,
            turn_seq: record.turn_seq,
            campaign_turn: record.campaign_turn,
            side_id: record.side_id.clone(),
            major_power_id: record.major_power_id.clone(),
            role_id: record.role_id.clone(),
            stage_id: record.stage_id.clone(),
            summary_text: record.summary_text.clone(),
            provenance: (&record.provenance).into(),
        }
    }
}

/// `StaffDispatchRequestDto` of design §2.7.1: a dispatch without the fields the bridge fills.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StaffDispatchRequestDto {
    /// The side of the staff.
    pub side_id: SideId,
    /// The power of the staff.
    pub major_power_id: MajorPowerId,
    /// The role that wrote it.
    pub role_id: RoleId,
    /// The stage of the staff cycle.
    pub stage_id: StageId,
    /// The redacted summary; text over the limit of `match_protocol` is cut.
    pub summary_text: String,
    /// Where it came from.
    pub provenance: DispatchProvenanceDto,
}

/// `StaffRecordsRequestDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StaffRecordsRequestDto {
    /// Which slot to read.
    pub source: ViewSourceDto,
    /// The side whose records are asked for.
    pub side_id: SideId,
}

/// `StaffRecordsDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct StaffRecordsDto {
    /// The dispatches of the side, in the order they were recorded.
    pub dispatches: Vec<StaffDispatchDto>,
    /// The memory banks of the side's powers.
    pub memory_envelopes: Vec<MemoryEnvelope>,
}
