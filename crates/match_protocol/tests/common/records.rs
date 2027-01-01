//! Plain dispatch, provenance, and memory-envelope record factories for integration tests.

use match_protocol::{DispatchProvenance, StaffDispatchRecord};
use serde_json::{Value, json};
use sim_core::{DigestHex, MemoryBankKind, MemoryEnvelope};

use super::scenario::slug;

/// Builds a valid benign [`DispatchProvenance`] with customizable provider, model, and fallback.
pub fn make_provenance(
    provider_id: &str,
    model_id: &str,
    fallback_cause: Option<&str>,
) -> DispatchProvenance {
    DispatchProvenance {
        provider_id: provider_id.to_owned(),
        model_id: model_id.to_owned(),
        prompt_static_hash: DigestHex([0x33; 32]),
        schema_hash: DigestHex([0x44; 32]),
        input_tokens: 512,
        output_tokens: 128,
        cached_input_tokens: 256,
        attempts: 1,
        fallback_used: fallback_cause.is_some(),
        fallback_cause: fallback_cause.map(str::to_owned),
    }
}

/// Builds a [`StaffDispatchRecord`] with standard non-secret provenance.
#[allow(clippy::too_many_arguments)]
pub fn make_dispatch(
    sequence: u32,
    turn_seq: u32,
    campaign_turn: u32,
    side_slug: &str,
    power_slug: &str,
    role_slug: &str,
    stage_slug: &str,
    summary_text: &str,
) -> StaffDispatchRecord {
    StaffDispatchRecord {
        sequence,
        turn_seq,
        campaign_turn,
        side_id: slug(side_slug),
        major_power_id: slug(power_slug),
        role_id: slug(role_slug),
        stage_id: slug(stage_slug),
        summary_text: summary_text.to_owned(),
        provenance: make_provenance("anthropic-local", "claude-staff-v1", None),
    }
}

/// Seals a valid v1 [`MemoryEnvelope`] for `(side_slug, power_slug, bank_kind)`.
pub fn make_memory_envelope(
    side_slug: &str,
    power_slug: &str,
    turn_updated: u32,
    bank_kind: MemoryBankKind,
    payload_utf8: &str,
) -> MemoryEnvelope {
    MemoryEnvelope::seal(
        slug(side_slug),
        slug(power_slug),
        turn_updated,
        bank_kind,
        payload_utf8.to_owned(),
    )
    .expect("valid memory envelope payload")
}

/// Builds a raw 7-field JSON object representing a `MemoryEnvelope` with explicit field overrides.
pub fn make_raw_memory_envelope_json(
    memory_schema_version: &str,
    side_slug: &str,
    power_slug: &str,
    turn_updated: u32,
    bank_kind: MemoryBankKind,
    payload_utf8: &str,
    payload_digest: DigestHex,
) -> Value {
    json!({
        "memory_schema_version": memory_schema_version,
        "side_id": side_slug,
        "major_power_id": power_slug,
        "turn_updated": turn_updated,
        "bank_kind": bank_kind,
        "payload_utf8": payload_utf8,
        "payload_digest": payload_digest,
    })
}
