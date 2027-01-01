//! Sliding-window staff dispatches, faction-scoped verified [`MemoryEnvelope`] storage, and
//! sealed-victory-gated cross-side accessors on [`MatchSession`] (`G-2`, `G-5`, `INV-2`, `INV-3`,
//! `INV-5`).

use fog_of_war::SimulationEngine;
use sim_core::{MajorPowerId, MemoryBankKind, MemoryEnvelope, SideId};

use super::MatchSession;
use crate::error::{
    MatchProtocolError, MatchProtocolErrorCode, map_memory_sim_error, map_turn_engine_error,
    poisoned_session_error,
};
use crate::save_codec::{scenario_power_side, validate_dispatch_against_record};
use crate::scanner::{
    scan_memory_payload_strict_json, scan_raw_json_keys_fallthrough,
    validate_dispatch_caps_and_scan,
};
use crate::wire::{StaffDispatchRecord, UnverifiedMemoryEnvelope};
use crate::{MAX_PBEM_BUNDLE_BYTES, MAX_RETAINED_STAFF_DISPATCHES};

impl MatchSession {
    /// Validates and appends a non-secret [`StaffDispatchRecord`] into the bounded FIFO sliding
    /// window (evicting the oldest/lowest-`sequence` entry when exceeding 256 records).
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`],
    /// [`MatchProtocolErrorCode::IntegerOverflow`] when open-turn `current_turn_seq + 1`
    /// overflows `u32`, [`MatchProtocolErrorCode::InvalidBoundary`] on turn window, sequence,
    /// unknown power, or attribution mismatches, [`MatchProtocolErrorCode::InvalidFormat`] on
    /// metadata byte-cap violations, or [`MatchProtocolErrorCode::CredentialRejected`] on
    /// `CINV-3` violations.
    pub fn record_staff_dispatch(
        &mut self,
        dispatch: StaffDispatchRecord,
    ) -> Result<(), MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        self.validate_dispatch_window_and_sequence(&dispatch)?;
        self.validate_live_dispatch_attribution(&dispatch)?;
        validate_dispatch_caps_and_scan(&dispatch)?;
        self.staff_dispatches.push(dispatch);
        if self.staff_dispatches.len() > MAX_RETAINED_STAFF_DISPATCHES {
            self.staff_dispatches.remove(0);
        }
        Ok(())
    }

    /// Returns retained staff dispatch records filtered strictly to `side_id` (`CINV-2`).
    pub fn staff_dispatches_for_side(&self, side_id: &SideId) -> Vec<&StaffDispatchRecord> {
        self.staff_dispatches
            .iter()
            .filter(|dispatch| dispatch.side_id == *side_id)
            .collect()
    }

    /// Validates and stores a faction-scoped [`MemoryEnvelope`] bound to `caller_side`.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`],
    /// [`MatchProtocolErrorCode::InvalidBoundary`] on unknown power, cross-side `caller_side`, or
    /// future `turn_updated`, [`MatchProtocolErrorCode::MemoryDigestMismatch`],
    /// [`MatchProtocolErrorCode::IncompatibleVersion`], [`MatchProtocolErrorCode::InvalidFormat`]
    /// on oversized payloads, [`MatchProtocolErrorCode::CredentialRejected`], or
    /// [`MatchProtocolErrorCode::SerializationError`] on invalid `payload_utf8` JSON.
    pub fn set_memory_envelope(
        &mut self,
        caller_side: &SideId,
        envelope: MemoryEnvelope,
    ) -> Result<(), MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        let scenario = self.engine.static_scenario();
        let Some(immutable_side_id) = scenario_power_side(scenario, &envelope.major_power_id)
        else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "memory envelope references unknown major power",
            ));
        };
        if *caller_side != immutable_side_id {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "caller side does not own target major power memory envelope",
            ));
        }
        let world = self.engine.world().map_err(map_turn_engine_error)?;
        envelope
            .verify_for_world(world, &envelope.major_power_id, envelope.bank_kind)
            .map_err(map_memory_sim_error)?;
        scan_memory_payload_strict_json(&envelope.payload_utf8)?;
        let slot_key = (envelope.major_power_id.clone(), envelope.bank_kind);
        self.memory_envelopes.insert(slot_key, envelope);
        Ok(())
    }

    /// Scans, parses, validates, and stores a UTF-8 JSON [`MemoryEnvelope`] bound to
    /// `caller_side`, enforcing a 16 MiB pre-parse byte cap before heap allocation.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`],
    /// [`MatchProtocolErrorCode::InvalidFormat`] when `raw_json` exceeds 16 MiB or `payload_utf8`
    /// exceeds 4 MiB, [`MatchProtocolErrorCode::CredentialRejected`],
    /// [`MatchProtocolErrorCode::SerializationError`],
    /// [`MatchProtocolErrorCode::InvalidBoundary`],
    /// [`MatchProtocolErrorCode::MemoryDigestMismatch`], or
    /// [`MatchProtocolErrorCode::IncompatibleVersion`].
    pub fn set_memory_envelope_json(
        &mut self,
        caller_side: &SideId,
        raw_json: &str,
    ) -> Result<(), MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        if raw_json.len() > MAX_PBEM_BUNDLE_BYTES {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "encoded memory envelope JSON exceeds 16 MiB",
            ));
        }
        scan_raw_json_keys_fallthrough(raw_json.as_bytes())?;
        let unverified: UnverifiedMemoryEnvelope =
            serde_json::from_str(raw_json).map_err(|_| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::SerializationError,
                    "memory envelope JSON failed strict deserialization",
                )
            })?;
        self.set_memory_envelope(caller_side, unverified.into_memory_envelope())
    }

    /// Reads the stored [`MemoryEnvelope`] for `(major_power_id, bank_kind)` after verifying
    /// `major_power_id` belongs to `caller_side`.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::InvalidBoundary`] on unknown power or cross-side
    /// `caller_side` mismatch.
    pub fn memory_envelope(
        &self,
        caller_side: &SideId,
        major_power_id: &MajorPowerId,
        bank_kind: MemoryBankKind,
    ) -> Result<Option<&MemoryEnvelope>, MatchProtocolError> {
        let Some(immutable_side_id) =
            scenario_power_side(self.engine.static_scenario(), major_power_id)
        else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "memory envelope lookup references unknown major power",
            ));
        };
        if *caller_side != immutable_side_id {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "caller side does not own target major power memory envelope",
            ));
        }
        Ok(self
            .memory_envelopes
            .get(&(major_power_id.clone(), bank_kind)))
    }

    /// Returns all retained staff dispatches across sides strictly after sealed campaign victory.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`] when poisoned or
    /// [`MatchProtocolErrorCode::InvalidBoundary`] when unsealed or non-terminal.
    pub fn all_staff_dispatches(&self) -> Result<&[StaffDispatchRecord], MatchProtocolError> {
        self.ensure_sealed_victory_protocol()?;
        Ok(&self.staff_dispatches)
    }

    /// Returns all retained verified memory envelopes across sides in canonical
    /// `(major_power_id, bank_kind)` order strictly after sealed campaign victory.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`] when poisoned or
    /// [`MatchProtocolErrorCode::InvalidBoundary`] when unsealed or non-terminal.
    pub fn all_memory_envelopes(&self) -> Result<Vec<&MemoryEnvelope>, MatchProtocolError> {
        self.ensure_sealed_victory_protocol()?;
        Ok(self.memory_envelopes.values().collect())
    }

    /// Validates `dispatch.turn_seq` bounds and strictly ascending `sequence`.
    fn validate_dispatch_window_and_sequence(
        &self,
        dispatch: &StaffDispatchRecord,
    ) -> Result<(), MatchProtocolError> {
        let upper_turn_bound = if self.is_sealed_victory() {
            self.current_turn_seq
        } else {
            self.current_turn_seq.checked_add(1).ok_or_else(|| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::IntegerOverflow,
                    "open-turn dispatch upper bound overflowed u32",
                )
            })?
        };
        if dispatch.turn_seq < 1 || dispatch.turn_seq > upper_turn_bound {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch turn_seq is outside allowed turn window",
            ));
        }
        if self
            .staff_dispatches
            .last()
            .is_some_and(|prior| dispatch.sequence <= prior.sequence)
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch sequence must be strictly ascending",
            ));
        }
        Ok(())
    }

    /// Validates `dispatch` side, power, and campaign turn against sealed record or live turn.
    fn validate_live_dispatch_attribution(
        &self,
        dispatch: &StaffDispatchRecord,
    ) -> Result<(), MatchProtocolError> {
        let scenario = self.engine.static_scenario();
        if dispatch.turn_seq <= self.current_turn_seq {
            let Some(record) = self.turn_records.get((dispatch.turn_seq - 1) as usize) else {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidBoundary,
                    "staff dispatch references missing committed turn record",
                ));
            };
            return validate_dispatch_against_record(scenario, dispatch, record);
        }
        let Some(immutable_side_id) = scenario_power_side(scenario, &dispatch.major_power_id)
        else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch references unknown major power",
            ));
        };
        if dispatch.side_id != immutable_side_id
            || dispatch.side_id != *self.engine.active_side_id()
            || dispatch.major_power_id != *self.engine.active_power()
            || dispatch.campaign_turn != self.engine.turn()
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "open-turn staff dispatch attribution disagrees with active power state",
            ));
        }
        Ok(())
    }
}
