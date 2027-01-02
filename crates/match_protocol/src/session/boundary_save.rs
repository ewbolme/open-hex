//! Save of the last clean boundary of a [`MatchSession`] while a power turn is open, so that a
//! host can keep the open turn's orders beside it (`wasm_bridge` design §2.6.1).

use fog_of_war::SimulationEngine;

use super::MatchSession;
use crate::error::{MatchProtocolError, MatchProtocolErrorCode, poisoned_session_error};
use crate::save_codec::{SaveEncodeInput, encode_save_container};

impl MatchSession {
    /// Writes the save container of the last clean boundary, also while a power turn is open.
    ///
    /// The container is built from the newest retained checkpoint and the committed turn records:
    /// its state hash and victor are the checkpoint's, and it holds the staff dispatches before
    /// the first one of a turn that is not closed. Memory envelopes are the latest ones, because
    /// the session keeps no older copy. With no open turn the container has the content of
    /// [`MatchSession::to_save_bytes`].
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`] for a poisoned session,
    /// [`MatchProtocolErrorCode::InvalidBoundary`] when the newest checkpoint is missing or is
    /// not the one of the last closed turn, and the encoding errors of
    /// [`MatchSession::to_save_bytes`].
    pub fn last_clean_turn_save_bytes(&self) -> Result<Vec<u8>, MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        let boundary_checkpoint = self
            .checkpoints
            .last()
            .filter(|checkpoint| checkpoint.turn_seq == self.current_turn_seq)
            .ok_or_else(|| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidBoundary,
                    "no checkpoint of the last closed turn is retained",
                )
            })?;
        let sealed_dispatch_count = self
            .staff_dispatches
            .iter()
            .position(|dispatch| dispatch.turn_seq > self.current_turn_seq)
            .unwrap_or(self.staff_dispatches.len());
        let sealed_dispatches = self
            .staff_dispatches
            .get(..sealed_dispatch_count)
            .unwrap_or_default();
        encode_save_container(SaveEncodeInput {
            scenario_bundle_hash: self.engine.static_scenario().bundle_hash(),
            match_id: &self.match_id,
            match_seed: self.match_seed,
            turn_seq: self.current_turn_seq,
            initial_state_hash: self.initial_state_hash,
            latest_state_hash: boundary_checkpoint.state_hash,
            latest_chain_hash: self.latest_chain_hash,
            victor: boundary_checkpoint.dynamic_state.turn_meta.victor,
            turn_records: &self.turn_records,
            checkpoints: &self.checkpoints,
            staff_dispatches: sealed_dispatches,
            memory_envelopes: &self.memory_envelopes,
        })
    }
}
