//! Relay-ready `PBEM` delta bundle export, JSON codec wrappers, and atomic import steps 1–8 for
//! [`MatchSession`] (`G-3`, `G-4`, `G-5`, `INV-1`..`INV-4`).

use fog_of_war::{FowErrorCode, SimulationEngine, TurnExecutionStage, ValidationErrorCode};
use sim_core::{
    CANONICAL_HASH_VERSION, RULESET_VERSION, SCHEMA_VERSION, ScenarioBundleHash, WorldState,
};
use turn_engine::{ReplayStep, ReplayStepError, TurnEngine, replay_steps};

use super::MatchSession;
use crate::PROTOCOL_VERSION;
use crate::error::{
    MatchProtocolError, MatchProtocolErrorCode, map_turn_engine_error, poisoned_session_error,
};
use crate::hash_chain::{TurnChainLinkInput, compute_turn_chain_hash};
use crate::pbem_codec::{
    bundle_from_record, bundle_matches_committed_record, decode_turn_bundle_json,
    encode_turn_bundle_json,
};
use crate::save_codec::prune_checkpoints;
use crate::save_codec::validate_no_interior_end_turns;
use crate::scanner::{validate_idempotency_key, validate_match_id};
use crate::wire::{
    CommittedTurnRecord, ImportBundleOutcome, PbemTurnBundle, ProtocolReplayStep,
    RetainedCheckpoint,
};

/// Result of Step 6 `turn_seq` classification before executing next-turn replay.
enum IdempotencyClassification {
    /// Duplicate committed turn matched byte-for-byte.
    AlreadyApplied,
    /// Valid next sequential turn ready for Step 7/8 replay.
    NextTurn,
}

impl MatchSession {
    /// Exports the sealed single-turn delta [`PbemTurnBundle`] for `turn_seq`.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::UnknownTurn`] when `turn_seq` is `0` or not committed.
    pub fn export_turn_bundle(&self, turn_seq: u32) -> Result<PbemTurnBundle, MatchProtocolError> {
        if turn_seq == 0 {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::UnknownTurn,
                "turn_seq 0 has no sealed PBEM delta bundle",
            ));
        }
        let Some(record) = self.turn_records.get((turn_seq - 1) as usize) else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::UnknownTurn,
                "requested turn_seq is not committed in session history",
            ));
        };
        Ok(bundle_from_record(
            &self.match_id,
            self.engine.static_scenario().bundle_hash(),
            record,
        ))
    }

    /// Encodes `bundle` as strict compact canonical UTF-8 JSON bounded by 16 MiB.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::InvalidFormat`],
    /// [`MatchProtocolErrorCode::CredentialRejected`], or
    /// [`MatchProtocolErrorCode::SerializationError`].
    pub fn encode_turn_bundle_json(bundle: &PbemTurnBundle) -> Result<String, MatchProtocolError> {
        encode_turn_bundle_json(bundle)
    }

    /// Decodes and validates a UTF-8 JSON `PbemTurnBundle` per `design.md` §2.4 Step 2 precedence.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::InvalidFormat`],
    /// [`MatchProtocolErrorCode::CredentialRejected`],
    /// [`MatchProtocolErrorCode::IncompatibleVersion`], or
    /// [`MatchProtocolErrorCode::SerializationError`].
    pub fn decode_turn_bundle_json(raw_json: &str) -> Result<PbemTurnBundle, MatchProtocolError> {
        decode_turn_bundle_json(raw_json)
    }

    /// Validates and atomically imports a deserialized [`PbemTurnBundle`] per `design.md` §2.4
    /// steps 1 and 3–8.
    ///
    /// On [`ImportBundleOutcome::Applied`], verified steps are applied directly onto the live
    /// `TurnEngine` after scratch-engine validation succeeds, preserving `FowTracker`'s
    /// `TurnEventLog` and `CombatReportLog` across consecutive co-allied imports and advancing
    /// `state_revision` monotonically (no reset to `1`).
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned`, `IncompatibleVersion`, `ScenarioMismatch`, `MatchMismatch`,
    /// `InvalidFormat`, `CredentialRejected`, `InvalidBoundary`, `HashChainCorrupted`,
    /// `IdempotencyConflict`, `StateHashMismatch`, `IntegerOverflow`, or `EngineError`, leaving
    /// `MatchSession` byte-identical.
    pub fn import_turn_bundle(
        &mut self,
        bundle: &PbemTurnBundle,
    ) -> Result<ImportBundleOutcome, MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        let scenario_hash = self.engine.static_scenario().bundle_hash();
        self.verify_bundle_envelope(bundle, scenario_hash)?;
        match self.classify_bundle_idempotency(bundle, scenario_hash)? {
            IdempotencyClassification::AlreadyApplied => Ok(ImportBundleOutcome::AlreadyApplied),
            IdempotencyClassification::NextTurn => {
                self.verify_next_turn_preconditions(bundle)?;
                self.replay_and_commit_bundle(bundle)
            }
        }
    }

    /// Decodes and atomically imports a UTF-8 JSON [`PbemTurnBundle`] per `design.md` §2.4 steps
    /// 1–8.
    ///
    /// On [`ImportBundleOutcome::Applied`], verified steps are applied onto the live `TurnEngine`,
    /// preserving `TurnEventLog` and `CombatReportLog` and advancing `state_revision`
    /// monotonically.
    ///
    /// # Errors
    ///
    /// Returns any error from [`Self::decode_turn_bundle_json`] or [`Self::import_turn_bundle`]
    /// with zero mutation on failure.
    pub fn import_turn_bundle_json(
        &mut self,
        raw_json: &str,
    ) -> Result<ImportBundleOutcome, MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        let bundle = decode_turn_bundle_json(raw_json)?;
        self.import_turn_bundle(&bundle)
    }

    /// Runs `import_turn_bundle` Steps 3–5 (versions, scenario, `match_id`, steps, `chain_hash`).
    fn verify_bundle_envelope(
        &self,
        bundle: &PbemTurnBundle,
        scenario_hash: ScenarioBundleHash,
    ) -> Result<(), MatchProtocolError> {
        let header = &bundle.header;
        if header.schema_version != SCHEMA_VERSION
            || header.protocol_version != PROTOCOL_VERSION
            || header.ruleset_version != RULESET_VERSION
            || header.canonical_hash_version != CANONICAL_HASH_VERSION
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::IncompatibleVersion,
                "PBEM bundle versions do not match supported v1 constants",
            ));
        }
        if header.scenario_bundle_hash != scenario_hash {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::ScenarioMismatch,
                "PBEM bundle scenario_bundle_hash does not match session scenario",
            ));
        }
        if header.match_id != self.match_id {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::MatchMismatch,
                "PBEM bundle match_id does not match session match_id",
            ));
        }
        validate_match_id(&header.match_id)?;
        validate_idempotency_key(&header.idempotency_key)?;
        let _ = validate_no_interior_end_turns(&bundle.steps)?;
        let recomputed_chain = compute_turn_chain_hash(TurnChainLinkInput {
            prev_chain_hash: header.prev_chain_hash,
            turn_seq: header.turn_seq,
            campaign_turn: header.campaign_turn,
            active_side: header.active_side,
            active_power: &header.active_power,
            idempotency_key: &header.idempotency_key,
            prev_state_hash: header.prev_state_hash,
            post_state_hash: header.post_state_hash,
            steps: &bundle.steps,
        })?;
        if recomputed_chain != header.chain_hash {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::HashChainCorrupted,
                "PBEM bundle chain_hash failed cryptographic verification",
            ));
        }
        Ok(())
    }

    /// Runs `import_turn_bundle` Step 6 (`turn_seq` bounds and duplicate idempotency check).
    fn classify_bundle_idempotency(
        &self,
        bundle: &PbemTurnBundle,
        scenario_hash: ScenarioBundleHash,
    ) -> Result<IdempotencyClassification, MatchProtocolError> {
        let turn_seq = bundle.header.turn_seq;
        if turn_seq == 0 {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "PBEM bundle turn_seq must be >= 1",
            ));
        }
        if turn_seq <= self.current_turn_seq {
            let Some(existing_record) = self.turn_records.get((turn_seq - 1) as usize) else {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::IdempotencyConflict,
                    "committed turn record missing for duplicate turn_seq",
                ));
            };
            return if bundle_matches_committed_record(
                &self.match_id,
                scenario_hash,
                bundle,
                existing_record,
            ) {
                Ok(IdempotencyClassification::AlreadyApplied)
            } else {
                Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::IdempotencyConflict,
                    "duplicate PBEM turn bundle conflicts with committed turn record",
                ))
            };
        }
        let next_turn_seq = self.current_turn_seq.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "session turn_seq reached u32::MAX ceiling",
            )
        })?;
        if turn_seq != next_turn_seq {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "PBEM bundle turn_seq skips ahead of next expected turn",
            ));
        }
        Ok(IdempotencyClassification::NextTurn)
    }

    /// Runs `import_turn_bundle` Step 7 preconditions against live session state.
    fn verify_next_turn_preconditions(
        &self,
        bundle: &PbemTurnBundle,
    ) -> Result<(), MatchProtocolError> {
        let header = &bundle.header;
        if self.stage() != TurnExecutionStage::TurnStart
            || !self.pending_steps.is_empty()
            || self.victor().is_some()
            || self
                .staff_dispatches
                .iter()
                .any(|dispatch| dispatch.turn_seq > self.current_turn_seq)
            || header.campaign_turn != self.engine.turn()
            || header.active_side != self.engine.active_side()
            || header.active_power != *self.engine.active_power()
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "session state or pre-turn metadata does not match inbound PBEM bundle",
            ));
        }
        if header.prev_chain_hash != self.latest_chain_hash {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::HashChainCorrupted,
                "PBEM bundle prev_chain_hash does not match latest_chain_hash",
            ));
        }
        if header.prev_state_hash != self.engine.state_hash() {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::StateHashMismatch,
                "PBEM bundle prev_state_hash does not match current session state hash",
            ));
        }
        if self
            .turn_records
            .iter()
            .any(|record| record.idempotency_key == header.idempotency_key)
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::IdempotencyConflict,
                "PBEM bundle idempotency_key is already used by an earlier committed turn",
            ));
        }
        Ok(())
    }

    /// Runs `import_turn_bundle` Step 8 clean-checkpoint replay and atomic state commit.
    fn replay_and_commit_bundle(
        &mut self,
        bundle: &PbemTurnBundle,
    ) -> Result<ImportBundleOutcome, MatchProtocolError> {
        let header = &bundle.header;
        let scenario = self.engine.static_scenario().clone();
        let Some(base_checkpoint) = self.checkpoints.last() else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "missing baseline checkpoint for PBEM bundle replay",
            ));
        };
        let replay_world =
            WorldState::from_checkpoint(scenario, base_checkpoint.dynamic_state.clone()).map_err(
                |_| {
                    MatchProtocolError::new(
                        MatchProtocolErrorCode::EngineError,
                        "failed to clone baseline checkpoint for PBEM bundle replay",
                    )
                },
            )?;
        let mut replay_engine = TurnEngine::from_world_unmodified(replay_world);
        let converted_steps: Vec<ReplayStep> =
            bundle.steps.iter().cloned().map(ReplayStep::from).collect();
        let outcome =
            replay_steps(&mut replay_engine, &converted_steps).map_err(|replay_error| {
                let post_victory_failure = replay_engine.victor().is_some()
                    || matches!(
                        replay_error.cause,
                        ReplayStepError::Engine(ref fow_error)
                            if fow_error.code == FowErrorCode::MatchEnded
                    )
                    || matches!(
                        replay_error.cause,
                        ReplayStepError::Validation(ref validation_error)
                            if validation_error.code() == ValidationErrorCode::MatchEnded
                    );
                if post_victory_failure {
                    MatchProtocolError::new(
                        MatchProtocolErrorCode::InvalidBoundary,
                        "PBEM bundle contains invalid steps after campaign victory",
                    )
                } else {
                    MatchProtocolError::new(
                        MatchProtocolErrorCode::EngineError,
                        "PBEM bundle replay failed during step execution",
                    )
                }
            })?;
        let has_trailing_end_turn = bundle
            .steps
            .last()
            .is_some_and(|step| matches!(step, ProtocolReplayStep::EndTurn {}));
        if !has_trailing_end_turn && outcome.victor.is_none() {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "PBEM bundle omitted trailing EndTurn without achieving victory",
            ));
        }
        if outcome.final_state_hash != header.post_state_hash {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::StateHashMismatch,
                "PBEM bundle post_state_hash diverges from replayed final state hash",
            ));
        }
        let post_world = replay_engine.world().map_err(map_turn_engine_error)?;
        let new_checkpoint = RetainedCheckpoint {
            turn_seq: header.turn_seq,
            state_hash: outcome.final_state_hash,
            dynamic_state: post_world.to_dynamic_state(),
        };
        let new_record = CommittedTurnRecord {
            turn_seq: header.turn_seq,
            campaign_turn: header.campaign_turn,
            active_side: header.active_side,
            active_power: header.active_power.clone(),
            idempotency_key: header.idempotency_key.clone(),
            prev_state_hash: header.prev_state_hash,
            post_state_hash: header.post_state_hash,
            prev_chain_hash: header.prev_chain_hash,
            chain_hash: header.chain_hash,
            steps: bundle.steps.clone(),
        };
        // Apply verified steps to live self.engine so TurnEventLog and CombatReportLog persist
        // across consecutive co-allied imports and state_revision advances monotonically.
        let live_outcome = replay_steps(&mut self.engine, &converted_steps);
        if !matches!(
            live_outcome,
            Ok(ref result) if result.final_state_hash == header.post_state_hash
        ) {
            self.engine = replay_engine;
        }
        self.current_turn_seq = header.turn_seq;
        self.latest_chain_hash = header.chain_hash;
        self.turn_records.push(new_record);
        self.checkpoints.push(new_checkpoint);
        prune_checkpoints(&mut self.checkpoints);
        Ok(ImportBundleOutcome::Applied)
    }
}
