//! Domain-tagged binary `SHA-256` hash-chain computation (`§2.2.4`) and zero-allocation canonical
//! JSON byte counting (`§2.2.6`).

use std::io;

use serde::Serialize;
use sha2::{Digest, Sha256};
use sim_core::{DigestHex, MajorPowerId, PlayableSide, ScenarioBundleHash, WorldStateHash};

use crate::error::{MatchProtocolError, MatchProtocolErrorCode, encode_checked_u32_length};
use crate::wire::ProtocolReplayStep;

/// Raw ASCII domain-separation prefix for all `match_protocol` hash-chain digests.
const HASH_CHAIN_DOMAIN_TAG: &[u8] = b"open-hex:match-protocol:chain:v1";

/// Computes raw SHA-256 [`DigestHex`] over `bytes`.
pub(crate) fn sha256_digest(bytes: &[u8]) -> DigestHex {
    let raw_digest: [u8; 32] = Sha256::digest(bytes).into();
    DigestHex(raw_digest)
}

/// Feeds a checked big-endian `u32` byte length followed by raw UTF-8 bytes into `hasher`.
fn update_length_prefixed(hasher: &mut Sha256, bytes: &[u8]) -> Result<(), MatchProtocolError> {
    let length_prefix = encode_checked_u32_length(bytes.len())?;
    hasher.update(length_prefix);
    hasher.update(bytes);
    Ok(())
}

/// Computes the `design.md` §2.2.4 genesis (`turn_seq == 0`) domain-tagged `chain_hash`.
pub(crate) fn compute_genesis_chain_hash(
    scenario_bundle_hash: ScenarioBundleHash,
    match_id: &str,
    match_seed_hex: &str,
    initial_state_hash: WorldStateHash,
) -> Result<DigestHex, MatchProtocolError> {
    let mut hasher = Sha256::new();
    hasher.update(HASH_CHAIN_DOMAIN_TAG);
    hasher.update([0x00_u8]);
    hasher.update(scenario_bundle_hash.0);
    update_length_prefixed(&mut hasher, match_id.as_bytes())?;
    update_length_prefixed(&mut hasher, match_seed_hex.as_bytes())?;
    hasher.update(initial_state_hash.0);
    let raw_digest: [u8; 32] = hasher.finalize().into();
    Ok(DigestHex(raw_digest))
}

/// Inputs for computing one sealed power turn's `design.md` §2.2.4 hash-chain link.
pub(crate) struct TurnChainLinkInput<'a> {
    /// Preceding domain-tagged hash-chain digest.
    pub(crate) prev_chain_hash: DigestHex,
    /// 1-based sealed power-turn sequence number.
    pub(crate) turn_seq: u32,
    /// 1-based campaign calendar turn on which this power turn executed.
    pub(crate) campaign_turn: u32,
    /// Playable faction side that owned this power turn.
    pub(crate) active_side: PlayableSide,
    /// Major power that owned this power turn.
    pub(crate) active_power: &'a MajorPowerId,
    /// Validated caller-supplied idempotency key.
    pub(crate) idempotency_key: &'a str,
    /// Canonical `WorldStateHash` immediately before this power turn began.
    pub(crate) prev_state_hash: WorldStateHash,
    /// Canonical `WorldStateHash` immediately after this power turn sealed.
    pub(crate) post_state_hash: WorldStateHash,
    /// Sealed replay steps serialized as compact canonical JSON.
    pub(crate) steps: &'a [ProtocolReplayStep],
}

/// Computes the `design.md` §2.2.4 per-turn (`turn_seq >= 1`) domain-tagged `chain_hash`.
pub(crate) fn compute_turn_chain_hash(
    input: TurnChainLinkInput<'_>,
) -> Result<DigestHex, MatchProtocolError> {
    let active_side_text = match input.active_side {
        PlayableSide::Allies => "allies",
        PlayableSide::Axis => "axis",
    };
    let steps_json = serde_json::to_vec(input.steps).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize replay steps for hash chain",
        )
    })?;
    let mut hasher = Sha256::new();
    hasher.update(HASH_CHAIN_DOMAIN_TAG);
    hasher.update([0x01_u8]);
    hasher.update(input.prev_chain_hash.0);
    hasher.update(input.turn_seq.to_be_bytes());
    hasher.update(input.campaign_turn.to_be_bytes());
    update_length_prefixed(&mut hasher, active_side_text.as_bytes())?;
    update_length_prefixed(&mut hasher, input.active_power.as_str().as_bytes())?;
    update_length_prefixed(&mut hasher, input.idempotency_key.as_bytes())?;
    hasher.update(input.prev_state_hash.0);
    hasher.update(input.post_state_hash.0);
    update_length_prefixed(&mut hasher, &steps_json)?;
    let raw_digest: [u8; 32] = hasher.finalize().into();
    Ok(DigestHex(raw_digest))
}

/// Zero-allocation [`io::Write`] sink counting emitted canonical JSON bytes with checked `u64`
/// arithmetic.
struct ByteCountingWriter {
    /// Total bytes written so far.
    count: u64,
    /// Set if byte counting would overflow `u64::MAX`.
    overflowed: bool,
}

impl io::Write for ByteCountingWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let chunk_len = u64::try_from(buffer.len()).map_err(|_| {
            self.overflowed = true;
            io::Error::other("byte length overflow")
        })?;
        self.count = self.count.checked_add(chunk_len).ok_or_else(|| {
            self.overflowed = true;
            io::Error::other("byte count overflow")
        })?;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Measures the exact compact canonical UTF-8 JSON byte size of `value` without allocating a
/// throwaway JSON buffer.
pub(crate) fn measure_canonical_json_bytes<T: Serialize>(
    value: &T,
) -> Result<u64, MatchProtocolError> {
    let mut writer = ByteCountingWriter {
        count: 0,
        overflowed: false,
    };
    let serialize_result = serde_json::to_writer(&mut writer, value);
    if writer.overflowed {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "canonical JSON byte count overflowed u64",
        ));
    }
    if serialize_result.is_err() {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to measure canonical JSON byte size",
        ));
    }
    Ok(writer.count)
}
