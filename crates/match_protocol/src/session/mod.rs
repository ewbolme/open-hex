//! Transport-agnostic live [`MatchSession`] isolating `TurnEngine`, enforcing
//! `TurnStart`/sealed-terminal boundaries, recording [`ProtocolReplayStep`] history, and coordinating
//! `PBEM` exchange, dispatches, memories, and [`RecordingSimulationEngine`] (`G-2`..`G-5`, `G-7`,
//! `INV-1`..`INV-5`).

mod pbem;
mod recording;
mod records;

use std::collections::BTreeMap;
use std::sync::Arc;

use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, EndTurnResult, FowError, FowErrorCode,
    FowView, ObserverView, RenderSlice, SimulationEngine, Stage2ValidationView, TheaterFowSlice,
    TurnEventLog, TurnExecutionStage, ValidationError,
};
use sim_core::{
    CommandNodeId, DigestHex, HexRect, MajorPowerId, MemoryBankKind, MemoryEnvelope, PlayableSide,
    RoleTopology, SideId, StaticScenario, TurnAction, WorldState, WorldStateHash,
};
use turn_engine::TurnEngine;

use crate::error::{
    MatchProtocolError, MatchProtocolErrorCode, map_turn_engine_error, poisoned_session_error,
};
use crate::hash_chain::{TurnChainLinkInput, compute_genesis_chain_hash, compute_turn_chain_hash};
use crate::pbem_codec::bundle_from_record;
use crate::save_codec::{
    SaveEncodeInput, TrailingEndTurnPolicy, encode_save_container, inspect_save_header,
    prune_checkpoints, validate_step_list_structure,
};
use crate::save_validation::decode_save_container;
use crate::scanner::{format_match_seed, validate_idempotency_key, validate_match_id};
use crate::wire::{
    CommittedTurnRecord, PbemTurnBundle, ProtocolReplayStep, RetainedCheckpoint, SaveHeader,
    StaffDispatchRecord,
};

pub use recording::RecordingSimulationEngine;

/// Transport-agnostic match session owning a private [`TurnEngine`], hash-chain history, bounded
/// clean checkpoints, sliding-window staff dispatches, and verified faction memory envelopes.
#[derive(Debug)]
pub struct MatchSession {
    /// Strictly private authoritative simulation engine (never exposed directly).
    pub(super) engine: TurnEngine,
    /// Match identifier validated against `^[A-Za-z0-9._-]{1,128}$`.
    pub(super) match_id: String,
    /// Deterministic match PRNG seed.
    pub(super) match_seed: u64,
    /// Count of sealed power turns (`0` before the first turn seal).
    pub(super) current_turn_seq: u32,
    /// Turn-0 post-init canonical `WorldStateHash`.
    pub(super) initial_state_hash: WorldStateHash,
    /// Latest domain-tagged SHA-256 hash-chain link.
    pub(super) latest_chain_hash: DigestHex,
    /// Committed sealed turn history (`1..=current_turn_seq`).
    pub(super) turn_records: Vec<CommittedTurnRecord>,
    /// Unsealed steps recorded during the currently open power turn.
    pub(super) pending_steps: Vec<ProtocolReplayStep>,
    /// Bounded retained `TurnStart` and sealed-terminal checkpoints.
    pub(super) checkpoints: Vec<RetainedCheckpoint>,
    /// Sliding-window retained staff dispatch records (`<= MAX_RETAINED_STAFF_DISPATCHES`).
    pub(super) staff_dispatches: Vec<StaffDispatchRecord>,
    /// Verified faction-scoped persistent memory envelopes keyed by `(major_power_id, bank_kind)`.
    pub(super) memory_envelopes: BTreeMap<(MajorPowerId, MemoryBankKind), MemoryEnvelope>,
}

/// Pre-validated turn-seal snapshot shared by `end_turn` and `seal_terminal_turn`.
struct TurnSealContext {
    /// Validated caller-supplied idempotency key.
    idempotency_key: String,
    /// Checked `current_turn_seq + 1`.
    next_turn_seq: u32,
    /// Pre-turn canonical `WorldStateHash` from the latest retained checkpoint.
    prev_state_hash: WorldStateHash,
    /// Pre-turn 1-based campaign calendar turn.
    campaign_turn: u32,
    /// Pre-turn active playable faction side.
    active_side: PlayableSide,
    /// Pre-turn active major power identifier.
    active_power: MajorPowerId,
}

/// Checks `engine` poison and post-victory guards returning `FowError` codes required by §2.2.5.
pub(super) fn ensure_live_mutable_fow(engine: &TurnEngine) -> Result<(), FowError> {
    if engine.is_poisoned() {
        return Err(FowError {
            code: FowErrorCode::StageViolation,
            message: "match session is poisoned after a prior engine fault",
        });
    }
    if engine.victor().is_some() {
        return Err(FowError {
            code: FowErrorCode::MatchEnded,
            message: "campaign has already ended with a declared victor",
        });
    }
    Ok(())
}

impl MatchSession {
    /// Creates a new [`MatchSession`] from pre-validated `scenario`, `match_id`, and `match_seed`.
    ///
    /// Computes the Turn-0 `initial_state_hash` and genesis `chain_hash`, sets
    /// `current_turn_seq == 0`, and retains the Turn-0 `TurnStart` checkpoint.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::InvalidFormat`] on bad `match_id` length/characters,
    /// [`MatchProtocolErrorCode::CredentialRejected`] on `CINV-3` violations,
    /// [`MatchProtocolErrorCode::IntegerOverflow`] on length-prefix overflow, or
    /// [`MatchProtocolErrorCode::EngineError`] if engine initialization fails.
    pub fn new(
        scenario: Arc<StaticScenario>,
        match_id: impl Into<String>,
        match_seed: u64,
    ) -> Result<Self, MatchProtocolError> {
        let match_id = match_id.into();
        validate_match_id(&match_id)?;
        let engine =
            TurnEngine::from_static_scenario(scenario.clone(), match_seed).map_err(|_| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::EngineError,
                    "failed to initialize TurnEngine from scenario",
                )
            })?;
        let world = engine.world().map_err(map_turn_engine_error)?;
        let initial_state_hash = engine.state_hash();
        let seed_hex = format_match_seed(match_seed);
        let latest_chain_hash = compute_genesis_chain_hash(
            scenario.bundle_hash(),
            &match_id,
            &seed_hex,
            initial_state_hash,
        )?;
        let initial_checkpoint = RetainedCheckpoint {
            turn_seq: 0,
            state_hash: initial_state_hash,
            dynamic_state: world.to_dynamic_state(),
        };
        Ok(Self {
            engine,
            match_id,
            match_seed,
            current_turn_seq: 0,
            initial_state_hash,
            latest_chain_hash,
            turn_records: Vec::new(),
            pending_steps: Vec::new(),
            checkpoints: vec![initial_checkpoint],
            staff_dispatches: Vec::new(),
            memory_envelopes: BTreeMap::new(),
        })
    }

    /// Decodes, verifies, and restores a [`MatchSession`] from framed `OHSV` `save_bytes`.
    ///
    /// Rebuilding `TurnEngine` from the latest verified checkpoint resets `FowTracker`'s per-side
    /// `state_revision` counters back to `1` and clears transient in-session `TurnEventLog` and
    /// `CombatReportLog` buffers (which live outside `WorldState`).
    ///
    /// # Errors
    ///
    /// Enforces `design.md` §2.4 `SaveContainer` validation steps 1–13 with zero partial state.
    pub fn from_save_bytes(
        scenario: Arc<StaticScenario>,
        save_bytes: &[u8],
    ) -> Result<Self, MatchProtocolError> {
        let decoded = decode_save_container(&scenario, save_bytes)?;
        let engine = TurnEngine::from_world_unmodified(decoded.latest_world);
        Ok(Self {
            engine,
            match_id: decoded.header.match_id,
            match_seed: decoded.match_seed,
            current_turn_seq: decoded.header.turn_seq,
            initial_state_hash: decoded.header.initial_state_hash,
            latest_chain_hash: decoded.header.latest_chain_hash,
            turn_records: decoded.turn_records,
            pending_steps: Vec::new(),
            checkpoints: decoded.checkpoints,
            staff_dispatches: decoded.staff_dispatches,
            memory_envelopes: decoded.memory_envelopes,
        })
    }

    /// Inspects and validates the uncompressed [`SaveHeader`] of `save_bytes` in `O(1)` without
    /// decompressing `SaveBody`.
    ///
    /// # Errors
    ///
    /// Enforces `design.md` §2.4 `SaveContainer` steps 1–4.
    pub fn inspect_save_header(save_bytes: &[u8]) -> Result<SaveHeader, MatchProtocolError> {
        inspect_save_header(save_bytes)
    }

    /// Serializes the current session into a framed raw-DEFLATE `OHSV` save container.
    ///
    /// Requires an unpoisoned session at a clean `TurnStart` or sealed-terminal boundary with zero
    /// pending steps, zero unsealed dispatches, and no transient `combat_support`. Saves contain
    /// both sides' private records and full world state, so they must remain private to the host
    /// until match completion.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`],
    /// [`MatchProtocolErrorCode::InvalidBoundary`],
    /// [`MatchProtocolErrorCode::InvalidFormat`],
    /// [`MatchProtocolErrorCode::SerializationError`],
    /// [`MatchProtocolErrorCode::CompressionError`], or
    /// [`MatchProtocolErrorCode::IntegerOverflow`].
    pub fn to_save_bytes(&self) -> Result<Vec<u8>, MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        if !self.pending_steps.is_empty()
            || (self.stage() != TurnExecutionStage::TurnStart && self.victor().is_none())
            || self
                .staff_dispatches
                .iter()
                .any(|dispatch| dispatch.turn_seq > self.current_turn_seq)
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "cannot save session with pending steps, mid-turn stage, or unsealed dispatches",
            ));
        }
        let world = self.engine.world().map_err(map_turn_engine_error)?;
        if world.turn_meta().combat_support.is_some() {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "cannot save session while transient combat_support is active",
            ));
        }
        encode_save_container(SaveEncodeInput {
            scenario_bundle_hash: self.engine.static_scenario().bundle_hash(),
            match_id: &self.match_id,
            match_seed: self.match_seed,
            turn_seq: self.current_turn_seq,
            initial_state_hash: self.initial_state_hash,
            latest_state_hash: self.engine.state_hash(),
            latest_chain_hash: self.latest_chain_hash,
            victor: self.engine.victor(),
            turn_records: &self.turn_records,
            checkpoints: &self.checkpoints,
            staff_dispatches: &self.staff_dispatches,
            memory_envelopes: &self.memory_envelopes,
        })
    }

    /// Writes the save container of the last clean boundary, also while a turn is open.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`] for a poisoned session and
    /// [`MatchProtocolErrorCode::InvalidBoundary`] for a missing or stale checkpoint.
    #[allow(clippy::todo)]
    pub fn last_clean_turn_save_bytes(&self) -> Result<Vec<u8>, MatchProtocolError> {
        todo!("match_protocol: MatchSession::last_clean_turn_save_bytes")
    }

    /// Returns a scoped [`SimulationEngine`] adapter recording successful actions while rejecting
    /// unkeyed `end_turn()`.
    pub fn recording_engine_mut(&mut self) -> RecordingSimulationEngine<'_> {
        RecordingSimulationEngine::new(self)
    }

    /// Returns the validated match identifier string.
    pub fn match_id(&self) -> &str {
        &self.match_id
    }

    /// Returns the canonical `u64` deterministic match PRNG seed.
    pub const fn match_seed(&self) -> u64 {
        self.match_seed
    }

    /// Returns the count of sealed power turns (`0` before the first turn seal).
    pub const fn current_turn_seq(&self) -> u32 {
        self.current_turn_seq
    }

    /// Returns the canonical Turn-0 post-init [`WorldStateHash`].
    pub const fn initial_state_hash(&self) -> WorldStateHash {
        self.initial_state_hash
    }

    /// Returns the open current turn's recorded [`ProtocolReplayStep`] slice so hosts can persist
    /// draft orders alongside the last clean save and replay them after a reload or crash.
    pub fn pending_steps(&self) -> &[ProtocolReplayStep] {
        &self.pending_steps
    }

    /// Returns the latest domain-tagged SHA-256 hash-chain link.
    pub const fn latest_chain_hash(&self) -> DigestHex {
        self.latest_chain_hash
    }

    /// Returns the current 1-based campaign calendar turn number.
    pub fn turn(&self) -> u32 {
        self.engine.turn()
    }

    /// Returns the currently active playable faction side enum.
    pub fn active_side(&self) -> PlayableSide {
        self.engine.active_side()
    }

    /// Returns the stable [`SideId`] of the currently active playable faction side.
    pub fn active_side_id(&self) -> &SideId {
        self.engine.active_side_id()
    }

    /// Returns the currently active major power identifier.
    pub fn active_power(&self) -> &MajorPowerId {
        self.engine.active_power()
    }

    /// Returns the permanent campaign victor, if declared.
    pub fn victor(&self) -> Option<PlayableSide> {
        self.engine.victor()
    }

    /// Returns the current monotonic [`TurnExecutionStage`].
    pub fn stage(&self) -> TurnExecutionStage {
        self.engine.stage()
    }

    /// Computes the canonical [`WorldStateHash`] of the live engine state.
    pub fn state_hash(&self) -> WorldStateHash {
        self.engine.state_hash()
    }

    /// Returns `true` iff the private `TurnEngine` latched its terminal write-fence poison bit.
    pub const fn is_poisoned(&self) -> bool {
        self.engine.is_poisoned()
    }

    /// Returns the public `(allies_victory_points, axis_victory_points)` scoreboard.
    ///
    /// # Errors
    ///
    /// Maps `TurnEngineError`: `SessionPoisoned -> SessionPoisoned`,
    /// `Fow(StageViolation) -> InvalidBoundary`, and other errors to `EngineError`.
    pub fn victory_points(&self) -> Result<(i64, i64), MatchProtocolError> {
        self.engine.victory_points().map_err(map_turn_engine_error)
    }

    /// Returns the coordinate-free derived [`RoleTopology`].
    pub fn role_topology(&self) -> &RoleTopology {
        self.engine.role_topology()
    }

    /// Projects a full-map Fog-of-War [`FowView`] for `side`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.engine.fow_view(side)
    }

    /// Returns the cached active-side [`FowView`].
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn active_fow_view(&self) -> Result<&FowView, FowError> {
        self.engine.active_fow_view()
    }

    /// Projects a dynamically AO-bounded [`TheaterFowSlice`] for `side`, `major_power_id`, and
    /// `theater_node_id`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.engine
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    /// Projects a viewport-bounded faction [`RenderSlice`] intersecting `viewport` for `side`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.engine.render_slice(side, viewport)
    }

    /// Returns the Stage 2 map-frozen composite [`Stage2ValidationView`].
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.engine.stage2_validation_view()
    }

    /// Projects a live unmasked [`ObserverView`] gated strictly behind sealed campaign victory.
    ///
    /// # Errors
    ///
    /// Returns [`FowErrorCode::ObserverNotAllowed`] whenever the session is poisoned, has unsealed
    /// pending steps, disagrees with its latest sealed checkpoint, or has no declared victor.
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.ensure_sealed_victory_fow()?;
        self.engine.observer_view()
    }

    /// Projects a live unmasked viewport [`RenderSlice`] gated strictly behind sealed victory.
    ///
    /// # Errors
    ///
    /// Returns [`FowErrorCode::ObserverNotAllowed`] whenever the session is poisoned, has unsealed
    /// pending steps, disagrees with its latest sealed checkpoint, or has no declared victor.
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.ensure_sealed_victory_fow()?;
        self.engine.observer_render_slice(viewport)
    }

    /// Returns `side`'s eagerly filtered [`TurnEventLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.engine.turn_event_log(side)
    }

    /// Returns `side`'s eagerly filtered [`CombatReportLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.engine.combat_reports(side)
    }

    /// Validates `action` read-only without cloning or mutating world state.
    ///
    /// # Errors
    ///
    /// Preserves typed [`ValidationError`] codes from the underlying simulation engine (including
    /// `ValidationErrorCode::RuleViolation` on poisoned sessions).
    pub fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        self.engine.validate_action(action)
    }

    /// Enters `TurnExecutionStage::Stage2Strategic` and records `ProtocolReplayStep::BeginStage2`
    /// on success.
    ///
    /// # Errors
    ///
    /// Returns [`FowErrorCode::StageViolation`] when poisoned, [`FowErrorCode::MatchEnded`]
    /// whenever `victor().is_some()`, or typed [`FowError`] codes from the underlying engine.
    pub fn begin_stage2(&mut self) -> Result<(), FowError> {
        ensure_live_mutable_fow(&self.engine)?;
        self.engine.begin_stage2()?;
        self.pending_steps.push(ProtocolReplayStep::BeginStage2 {});
        Ok(())
    }

    /// Exits `TurnExecutionStage::Stage2Strategic` and records `ProtocolReplayStep::FinishStage2`
    /// on success.
    ///
    /// # Errors
    ///
    /// Returns [`FowErrorCode::StageViolation`] when poisoned, [`FowErrorCode::MatchEnded`]
    /// whenever `victor().is_some()`, or typed [`FowError`] codes from the underlying engine.
    pub fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        ensure_live_mutable_fow(&self.engine)?;
        let view = self.engine.finish_stage2()?;
        self.pending_steps.push(ProtocolReplayStep::FinishStage2 {});
        Ok(view)
    }

    /// Validates and executes `action`, appending `ProtocolReplayStep::ApplyAction` strictly on
    /// `Ok`.
    ///
    /// # Errors
    ///
    /// Returns `ApplyActionError::Engine(StageViolation)` when poisoned,
    /// `ApplyActionError::Engine(MatchEnded)` whenever `victor().is_some()`, or typed
    /// [`ApplyActionError`] from the underlying engine.
    pub fn apply_action(
        &mut self,
        action: &TurnAction,
    ) -> Result<ApplyActionResult, ApplyActionError> {
        ensure_live_mutable_fow(&self.engine).map_err(ApplyActionError::Engine)?;
        let result = self.engine.apply_action(action)?;
        self.pending_steps.push(ProtocolReplayStep::ApplyAction {
            action: action.clone(),
        });
        Ok(result)
    }

    /// Completes the active major power's turn, seals the turn record and hash-chain link with
    /// `idempotency_key`, captures a pruned checkpoint, and returns `(EndTurnResult,
    /// PbemTurnBundle)`.
    ///
    /// End-of-turn victories (round cap, expired decision, capitulation, or round-start event)
    /// seal cleanly with trailing `ProtocolReplayStep::EndTurn {}`.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`],
    /// [`MatchProtocolErrorCode::InvalidBoundary`],
    /// [`MatchProtocolErrorCode::InvalidFormat`],
    /// [`MatchProtocolErrorCode::CredentialRejected`],
    /// [`MatchProtocolErrorCode::IdempotencyConflict`],
    /// [`MatchProtocolErrorCode::IntegerOverflow`], or
    /// [`MatchProtocolErrorCode::EngineError`].
    pub fn end_turn(
        &mut self,
        idempotency_key: impl Into<String>,
    ) -> Result<(EndTurnResult, PbemTurnBundle), MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        if self.stage() == TurnExecutionStage::Stage2Strategic || self.victor().is_some() {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "end_turn is unavailable during Stage 2 strategic orders or after victory",
            ));
        }
        let seal_context = self.prepare_turn_seal(idempotency_key)?;
        // Pre-validate candidate steps and serializability before mutating self.engine.
        let mut candidate_steps = self.pending_steps.clone();
        candidate_steps.push(ProtocolReplayStep::EndTurn {});
        validate_step_list_structure(&candidate_steps, TrailingEndTurnPolicy::Required)?;
        let _ = serde_json::to_vec(&candidate_steps).map_err(|_| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::SerializationError,
                "failed to serialize replay steps for hash chain",
            )
        })?;
        let end_turn_result = self.engine.end_turn().map_err(|fow_error| {
            let code = if self.engine.is_poisoned() {
                MatchProtocolErrorCode::SessionPoisoned
            } else if fow_error.code == FowErrorCode::StageViolation {
                MatchProtocolErrorCode::InvalidBoundary
            } else {
                MatchProtocolErrorCode::EngineError
            };
            MatchProtocolError::new(code, "turn engine failed to complete turn")
        })?;
        let trailing_policy = if self.engine.victor().is_some() {
            TrailingEndTurnPolicy::Optional
        } else {
            TrailingEndTurnPolicy::Required
        };
        let bundle = self.commit_sealed_turn(seal_context, candidate_steps, trailing_policy)?;
        Ok((end_turn_result, bundle))
    }

    /// Seals an unsealed mid-turn victory directly from recorded `pending_steps` without calling
    /// `TurnEngine::end_turn()` or appending a trailing `EndTurn` step.
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`],
    /// [`MatchProtocolErrorCode::InvalidBoundary`] (non-terminal, empty `pending_steps`, or any
    /// `EndTurn` in `pending_steps`), [`MatchProtocolErrorCode::InvalidFormat`],
    /// [`MatchProtocolErrorCode::CredentialRejected`],
    /// [`MatchProtocolErrorCode::IdempotencyConflict`], or
    /// [`MatchProtocolErrorCode::IntegerOverflow`].
    pub fn seal_terminal_turn(
        &mut self,
        idempotency_key: impl Into<String>,
    ) -> Result<PbemTurnBundle, MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        if self.victor().is_none()
            || self.pending_steps.is_empty()
            || self
                .pending_steps
                .iter()
                .any(|step| matches!(step, ProtocolReplayStep::EndTurn {}))
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "seal_terminal_turn requires an unsealed mid-turn victory with non-EndTurn steps",
            ));
        }
        let seal_context = self.prepare_turn_seal(idempotency_key)?;
        let candidate_steps = self.pending_steps.clone();
        self.commit_sealed_turn(
            seal_context,
            candidate_steps,
            TrailingEndTurnPolicy::Optional,
        )
    }

    /// Recovers a poisoned session back to the latest verified checkpoint, clearing pending steps,
    /// discarding unsealed dispatches, resetting `FowTracker`'s `state_revision` counters to `1`,
    /// and clearing transient in-session `TurnEventLog` and `CombatReportLog` buffers.
    ///
    /// # Errors
    ///
    /// Fails closed with [`MatchProtocolErrorCode::InvalidBoundary`] (zero mutation) when the
    /// session is not poisoned, or [`MatchProtocolErrorCode::StateHashMismatch`] if the retained
    /// checkpoint fails verification.
    pub fn recover_last_clean_turn(&mut self) -> Result<(), MatchProtocolError> {
        if !self.is_poisoned() {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "recover_last_clean_turn requires a poisoned session",
            ));
        }
        let Some(latest_checkpoint) = self.checkpoints.last() else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "no verified checkpoint available for recovery",
            ));
        };
        let scenario = self.engine.static_scenario().clone();
        let restored_world =
            WorldState::from_checkpoint(scenario, latest_checkpoint.dynamic_state.clone())
                .map_err(|_| {
                    MatchProtocolError::new(
                        MatchProtocolErrorCode::StateHashMismatch,
                        "latest clean checkpoint failed restoration during recovery",
                    )
                })?;
        if restored_world.compute_hash() != latest_checkpoint.state_hash {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::StateHashMismatch,
                "latest clean checkpoint hash diverged during recovery",
            ));
        }
        self.engine = TurnEngine::from_world_unmodified(restored_world);
        self.pending_steps.clear();
        let turn_seq_ceiling = self.current_turn_seq;
        self.staff_dispatches
            .retain(|dispatch| dispatch.turn_seq <= turn_seq_ceiling);
        Ok(())
    }

    /// Returns `true` iff the session is unpoisoned, has zero pending steps, has a declared
    /// victor, and its latest retained checkpoint matches the live engine's terminal state.
    pub(crate) fn is_sealed_victory(&self) -> bool {
        let Some(victor) = self.victor() else {
            return false;
        };
        !self.is_poisoned()
            && self.pending_steps.is_empty()
            && self.checkpoints.last().is_some_and(|checkpoint| {
                checkpoint.turn_seq == self.current_turn_seq
                    && checkpoint.state_hash == self.engine.state_hash()
                    && checkpoint.dynamic_state.turn_meta.victor == Some(victor)
            })
    }

    /// Returns a read-only borrow of the scenario shared across `ReplaySession`.
    pub(crate) fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.engine.static_scenario()
    }

    /// Returns committed turn records for `ReplaySession::from_completed_session`.
    pub(crate) fn turn_records(&self) -> &[CommittedTurnRecord] {
        &self.turn_records
    }

    /// Returns retained checkpoints for `ReplaySession::from_completed_session`.
    pub(crate) fn checkpoints(&self) -> &[RetainedCheckpoint] {
        &self.checkpoints
    }

    /// Returns retained staff dispatches for `ReplaySession::from_completed_session`.
    pub(crate) fn staff_dispatches_slice(&self) -> &[StaffDispatchRecord] {
        &self.staff_dispatches
    }

    /// Returns retained memory envelopes cloned in canonical order for `ReplaySession`.
    pub(crate) fn memory_envelopes_vec(&self) -> Vec<MemoryEnvelope> {
        self.memory_envelopes.values().cloned().collect()
    }

    /// Checks the sealed-victory gate returning `MatchProtocolError`.
    pub(crate) fn ensure_sealed_victory_protocol(&self) -> Result<(), MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        if !self.is_sealed_victory() {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "cross-side inspection requires a sealed victorious campaign",
            ));
        }
        Ok(())
    }

    /// Checks the sealed-victory gate returning `FowErrorCode::ObserverNotAllowed`.
    fn ensure_sealed_victory_fow(&self) -> Result<(), FowError> {
        if !self.is_sealed_victory() {
            return Err(FowError {
                code: FowErrorCode::ObserverNotAllowed,
                message: "live observer projection requires a sealed victorious campaign",
            });
        }
        Ok(())
    }

    /// Validates `idempotency_key`, checks `current_turn_seq + 1`, and snapshots pre-turn state.
    fn prepare_turn_seal(
        &self,
        idempotency_key: impl Into<String>,
    ) -> Result<TurnSealContext, MatchProtocolError> {
        let idempotency_key = idempotency_key.into();
        validate_idempotency_key(&idempotency_key)?;
        if self
            .turn_records
            .iter()
            .any(|record| record.idempotency_key == idempotency_key)
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::IdempotencyConflict,
                "idempotency_key is already used by an earlier committed turn",
            ));
        }
        let next_turn_seq = self.current_turn_seq.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "turn_seq reached u32::MAX ceiling",
            )
        })?;
        let Some(prev_state_hash) = self
            .checkpoints
            .last()
            .map(|checkpoint| checkpoint.state_hash)
        else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "missing baseline checkpoint before sealing turn",
            ));
        };
        Ok(TurnSealContext {
            idempotency_key,
            next_turn_seq,
            prev_state_hash,
            campaign_turn: self.engine.turn(),
            active_side: self.engine.active_side(),
            active_power: self.engine.active_power().clone(),
        })
    }

    /// Validates candidate steps, computes `chain_hash`, builds checkpoint & bundle, and mutates
    /// `self` (including clearing `pending_steps`) strictly in the final infallible commit step.
    fn commit_sealed_turn(
        &mut self,
        seal_context: TurnSealContext,
        steps: Vec<ProtocolReplayStep>,
        trailing_policy: TrailingEndTurnPolicy,
    ) -> Result<PbemTurnBundle, MatchProtocolError> {
        validate_step_list_structure(&steps, trailing_policy)?;
        let post_state_hash = self.engine.state_hash();
        let prev_chain_hash = self.latest_chain_hash;
        let chain_hash = compute_turn_chain_hash(TurnChainLinkInput {
            prev_chain_hash,
            turn_seq: seal_context.next_turn_seq,
            campaign_turn: seal_context.campaign_turn,
            active_side: seal_context.active_side,
            active_power: &seal_context.active_power,
            idempotency_key: &seal_context.idempotency_key,
            prev_state_hash: seal_context.prev_state_hash,
            post_state_hash,
            steps: &steps,
        })?;
        let world = self.engine.world().map_err(map_turn_engine_error)?;
        let checkpoint = RetainedCheckpoint {
            turn_seq: seal_context.next_turn_seq,
            state_hash: post_state_hash,
            dynamic_state: world.to_dynamic_state(),
        };
        let record = CommittedTurnRecord {
            turn_seq: seal_context.next_turn_seq,
            campaign_turn: seal_context.campaign_turn,
            active_side: seal_context.active_side,
            active_power: seal_context.active_power,
            idempotency_key: seal_context.idempotency_key,
            prev_state_hash: seal_context.prev_state_hash,
            post_state_hash,
            prev_chain_hash,
            chain_hash,
            steps,
        };
        let bundle = bundle_from_record(
            &self.match_id,
            self.engine.static_scenario().bundle_hash(),
            &record,
        );
        // Final infallible commit so failed seals never drop pending_steps or flip victory gates.
        self.pending_steps.clear();
        self.current_turn_seq = seal_context.next_turn_seq;
        self.latest_chain_hash = chain_hash;
        self.turn_records.push(record);
        self.checkpoints.push(checkpoint);
        prune_checkpoints(&mut self.checkpoints);
        Ok(bundle)
    }

    /// White-box test hook overriding `current_turn_seq` to exercise `u32::MAX` overflow guards.
    #[cfg(test)]
    pub(crate) fn set_current_turn_seq_for_test(&mut self, turn_seq: u32) {
        self.current_turn_seq = turn_seq;
    }

    /// White-box test hook replacing the private engine world to test stale `combat_support`
    /// rejection in `to_save_bytes`.
    #[cfg(test)]
    pub(crate) fn replace_engine_world_for_test(&mut self, world: WorldState) {
        self.engine = TurnEngine::from_world_unmodified(world);
    }

    /// White-box test hook inserting a dispatch directly to verify unsealed-dispatch guards on
    /// `ReplaySession::from_completed_session`.
    #[cfg(test)]
    pub(crate) fn push_dispatch_unchecked_for_test(&mut self, dispatch: StaffDispatchRecord) {
        self.staff_dispatches.push(dispatch);
    }
}
