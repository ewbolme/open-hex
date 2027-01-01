//! Transport-agnostic live [`MatchSession`] boundary isolating `TurnEngine`, recording
//! [`ProtocolReplayStep`] history, enforcing `TurnStart`/sealed-terminal boundaries, handling
//! `PBEM` bundle exchange, and guarding faction-scoped dispatches and memories (`G-2`..`G-5`,
//! `G-7`, `INV-1`..`INV-5`).

use std::collections::BTreeMap;
use std::sync::Arc;

use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, EndTurnResult, FowError, FowErrorCode,
    FowView, ObserverView, RenderSlice, SimulationEngine, Stage2ValidationView, TheaterFowSlice,
    TurnEventLog, TurnExecutionStage, ValidationError, ValidationErrorCode,
};
use sim_core::{
    CANONICAL_HASH_VERSION, CommandNodeId, DigestHex, HexRect, MajorPowerId, MemoryBankKind,
    MemoryEnvelope, PlayableSide, RULESET_VERSION, RoleTopology, SCHEMA_VERSION, SideId,
    StaticScenario, TurnAction, WorldState, WorldStateHash,
};
use turn_engine::{ReplayStep, ReplayStepError, TurnEngine, replay_steps};

use crate::codec::{
    SaveEncodeInput, decode_save_container, decode_turn_bundle_json, encode_save_container,
    encode_turn_bundle_json, inspect_save_header, prune_checkpoints, scenario_playable_side,
    scenario_power_side, validate_step_list_structure,
};
use crate::error::{
    MatchProtocolError, MatchProtocolErrorCode, map_memory_sim_error, map_turn_engine_error,
    poisoned_session_error,
};
use crate::hash_chain::{TurnChainLinkInput, compute_genesis_chain_hash, compute_turn_chain_hash};
use crate::scanner::{
    format_match_seed, scan_memory_payload_strict_json, scan_raw_json_keys_fallthrough,
    validate_dispatch_caps_and_scan, validate_idempotency_key, validate_match_id,
};
use crate::wire::{
    CommittedTurnRecord, ImportBundleOutcome, PbemTurnBundle, PbemTurnBundleHeader,
    ProtocolReplayStep, RetainedCheckpoint, SaveHeader, StaffDispatchRecord,
    UnverifiedMemoryEnvelope,
};
use crate::{MAX_RETAINED_STAFF_DISPATCHES, PROTOCOL_VERSION};

/// Transport-agnostic match session owning a private [`TurnEngine`], hash-chain history, bounded
/// clean checkpoints, sliding-window staff dispatches, and verified faction memory envelopes.
#[derive(Debug)]
pub struct MatchSession {
    /// Strictly private authoritative simulation engine (never exposed directly).
    engine: TurnEngine,
    /// Match identifier validated against `^[A-Za-z0-9._-]{1,128}$`.
    match_id: String,
    /// Deterministic match PRNG seed.
    match_seed: u64,
    /// Count of sealed power turns (`0` before the first turn seal).
    current_turn_seq: u32,
    /// Turn-0 post-init canonical `WorldStateHash`.
    initial_state_hash: WorldStateHash,
    /// Latest domain-tagged SHA-256 hash-chain link.
    latest_chain_hash: DigestHex,
    /// Committed sealed turn history (`1..=current_turn_seq`).
    turn_records: Vec<CommittedTurnRecord>,
    /// Unsealed steps recorded during the currently open power turn.
    pending_steps: Vec<ProtocolReplayStep>,
    /// Bounded retained `TurnStart` and sealed-terminal checkpoints.
    checkpoints: Vec<RetainedCheckpoint>,
    /// Sliding-window retained staff dispatch records (`<= MAX_RETAINED_STAFF_DISPATCHES`).
    staff_dispatches: Vec<StaffDispatchRecord>,
    /// Verified faction-scoped persistent memory envelopes keyed by `(major_power_id, bank_kind)`.
    memory_envelopes: BTreeMap<(MajorPowerId, MemoryBankKind), MemoryEnvelope>,
}

/// Scoped [`SimulationEngine`] adapter returned by [`MatchSession::recording_engine_mut`] that
/// enforces poison, post-victory, and sealed-victory guards while recording successful steps.
#[derive(Debug)]
pub struct RecordingSimulationEngine<'session> {
    /// Borrowed parent live match session receiving recorded `ProtocolReplayStep` entries.
    session: &'session mut MatchSession,
}

/// Builds a [`PbemTurnBundle`] from a sealed [`CommittedTurnRecord`].
fn bundle_from_record(
    match_id: &str,
    scenario_hash: sim_core::ScenarioBundleHash,
    record: &CommittedTurnRecord,
) -> PbemTurnBundle {
    PbemTurnBundle {
        header: PbemTurnBundleHeader {
            schema_version: SCHEMA_VERSION.to_owned(),
            protocol_version: PROTOCOL_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            scenario_bundle_hash: scenario_hash,
            match_id: match_id.to_owned(),
            turn_seq: record.turn_seq,
            campaign_turn: record.campaign_turn,
            active_side: record.active_side,
            active_power: record.active_power.clone(),
            idempotency_key: record.idempotency_key.clone(),
            prev_state_hash: record.prev_state_hash,
            post_state_hash: record.post_state_hash,
            prev_chain_hash: record.prev_chain_hash,
            chain_hash: record.chain_hash,
        },
        steps: record.steps.clone(),
    }
}

/// Returns `true` iff `bundle` matches a previously committed `record` across every header field
/// and exact replay step sequence.
fn bundle_matches_committed_record(
    match_id: &str,
    scenario_hash: sim_core::ScenarioBundleHash,
    bundle: &PbemTurnBundle,
    record: &CommittedTurnRecord,
) -> bool {
    let header = &bundle.header;
    header.scenario_bundle_hash == scenario_hash
        && header.match_id == match_id
        && header.turn_seq == record.turn_seq
        && header.campaign_turn == record.campaign_turn
        && header.active_side == record.active_side
        && header.active_power == record.active_power
        && header.idempotency_key == record.idempotency_key
        && header.prev_state_hash == record.prev_state_hash
        && header.post_state_hash == record.post_state_hash
        && header.prev_chain_hash == record.prev_chain_hash
        && header.chain_hash == record.chain_hash
        && bundle.steps == record.steps
}

/// Checks `engine` poison and post-victory guards returning `FowError` codes required by §2.2.5.
fn ensure_live_mutable_fow(engine: &TurnEngine) -> Result<(), FowError> {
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

    /// Inspects and validates the uncompressed [`SaveHeader`] of `save_bytes` in `O(1)`.
    pub fn inspect_save_header(save_bytes: &[u8]) -> Result<SaveHeader, MatchProtocolError> {
        inspect_save_header(save_bytes)
    }

    /// Serializes the current session into a framed, deflate-compressed `OHSV` save container.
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

    /// Returns a scoped [`SimulationEngine`] adapter recording successful actions while rejecting
    /// unkeyed `end_turn()`.
    pub fn recording_engine_mut(&mut self) -> RecordingSimulationEngine<'_> {
        RecordingSimulationEngine { session: self }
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
    pub fn victory_points(&self) -> Result<(i64, i64), MatchProtocolError> {
        self.engine.victory_points().map_err(map_turn_engine_error)
    }

    /// Returns the coordinate-free derived [`RoleTopology`].
    pub fn role_topology(&self) -> &RoleTopology {
        self.engine.role_topology()
    }

    /// Projects a full-map Fog-of-War [`FowView`] for `side`.
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.engine.fow_view(side)
    }

    /// Returns the cached active-side [`FowView`].
    pub fn active_fow_view(&self) -> Result<&FowView, FowError> {
        self.engine.active_fow_view()
    }

    /// Projects a dynamically AO-bounded [`TheaterFowSlice`].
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
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.engine.render_slice(side, viewport)
    }

    /// Returns the Stage 2 map-frozen composite [`Stage2ValidationView`].
    pub fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.engine.stage2_validation_view()
    }

    /// Projects a live unmasked [`ObserverView`] gated strictly behind sealed campaign victory.
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.ensure_sealed_victory_fow()?;
        self.engine.observer_view()
    }

    /// Projects a live unmasked viewport [`RenderSlice`] gated strictly behind sealed victory.
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.ensure_sealed_victory_fow()?;
        self.engine.observer_render_slice(viewport)
    }

    /// Returns `side`'s eagerly filtered [`TurnEventLog`] snapshot for the current turn.
    pub fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.engine.turn_event_log(side)
    }

    /// Returns `side`'s eagerly filtered [`CombatReportLog`] snapshot for the current turn.
    pub fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.engine.combat_reports(side)
    }

    /// Validates `action` read-only without cloning or mutating world state.
    pub fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        if self.is_poisoned() {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "match session is poisoned after a prior engine fault",
            ));
        }
        self.engine.validate_action(action)
    }

    /// Enters `TurnExecutionStage::Stage2Strategic` and records `ProtocolReplayStep::BeginStage2`
    /// on success.
    pub fn begin_stage2(&mut self) -> Result<(), FowError> {
        ensure_live_mutable_fow(&self.engine)?;
        self.engine.begin_stage2()?;
        self.pending_steps.push(ProtocolReplayStep::BeginStage2 {});
        Ok(())
    }

    /// Exits `TurnExecutionStage::Stage2Strategic` and records `ProtocolReplayStep::FinishStage2`
    /// on success.
    pub fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        ensure_live_mutable_fow(&self.engine)?;
        let view = self.engine.finish_stage2()?;
        self.pending_steps.push(ProtocolReplayStep::FinishStage2 {});
        Ok(view)
    }

    /// Validates and executes `action`, appending `ProtocolReplayStep::ApplyAction` strictly on
    /// `Ok`.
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

    /// Completes the active major power's turn, seals the turn record and hash-chain link, and
    /// returns `(EndTurnResult, PbemTurnBundle)`.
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
        let idempotency_key = idempotency_key.into();
        validate_idempotency_key(&idempotency_key)?;
        let next_turn_seq = self.current_turn_seq.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "turn_seq reached u32::MAX ceiling",
            )
        })?;
        let Some(prev_state_hash) = self.checkpoints.last().map(|cp| cp.state_hash) else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "missing baseline checkpoint before end_turn",
            ));
        };
        let campaign_turn = self.engine.turn();
        let active_side = self.engine.active_side();
        let active_power = self.engine.active_power().clone();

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

        let mut sealed_steps = std::mem::take(&mut self.pending_steps);
        sealed_steps.push(ProtocolReplayStep::EndTurn {});
        let post_state_hash = self.engine.state_hash();
        let bundle = self.commit_sealed_turn(
            next_turn_seq,
            campaign_turn,
            active_side,
            active_power,
            idempotency_key,
            prev_state_hash,
            post_state_hash,
            sealed_steps,
        )?;
        Ok((end_turn_result, bundle))
    }

    /// Seals an unsealed mid-turn victory directly from recorded `pending_steps` without calling
    /// `TurnEngine::end_turn()` or appending a trailing `EndTurn` step.
    pub fn seal_terminal_turn(
        &mut self,
        idempotency_key: impl Into<String>,
    ) -> Result<PbemTurnBundle, MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        if self.victor().is_none() || self.pending_steps.is_empty() {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "seal_terminal_turn requires an unsealed mid-turn victory with pending steps",
            ));
        }
        let idempotency_key = idempotency_key.into();
        validate_idempotency_key(&idempotency_key)?;
        let next_turn_seq = self.current_turn_seq.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "turn_seq reached u32::MAX ceiling",
            )
        })?;
        let Some(prev_state_hash) = self.checkpoints.last().map(|cp| cp.state_hash) else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "missing baseline checkpoint before seal_terminal_turn",
            ));
        };
        let campaign_turn = self.engine.turn();
        let active_side = self.engine.active_side();
        let active_power = self.engine.active_power().clone();
        let post_state_hash = self.engine.state_hash();
        let sealed_steps = std::mem::take(&mut self.pending_steps);
        self.commit_sealed_turn(
            next_turn_seq,
            campaign_turn,
            active_side,
            active_power,
            idempotency_key,
            prev_state_hash,
            post_state_hash,
            sealed_steps,
        )
    }

    /// Recovers a poisoned session back to the latest verified checkpoint.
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

    /// Exports the sealed single-turn delta [`PbemTurnBundle`] for `turn_seq`.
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

    /// Encodes `bundle` as strict compact canonical UTF-8 JSON bounded by `MAX_PBEM_BUNDLE_BYTES`.
    pub fn encode_turn_bundle_json(bundle: &PbemTurnBundle) -> Result<String, MatchProtocolError> {
        encode_turn_bundle_json(bundle)
    }

    /// Decodes and validates a UTF-8 JSON `PbemTurnBundle` per `design.md` §2.4 Step 2 precedence.
    pub fn decode_turn_bundle_json(raw_json: &str) -> Result<PbemTurnBundle, MatchProtocolError> {
        decode_turn_bundle_json(raw_json)
    }

    /// Validates and atomically imports a deserialized [`PbemTurnBundle`] per `design.md` §2.4.
    pub fn import_turn_bundle(
        &mut self,
        bundle: &PbemTurnBundle,
    ) -> Result<ImportBundleOutcome, MatchProtocolError> {
        // Step 1: only poison is checked ahead of Step 6 idempotency.
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
        let header = &bundle.header;
        let scenario = self.engine.static_scenario().clone();
        // Step 3: versions, scenario hash, match_id, identifier grammars & CINV-3.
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
        if header.scenario_bundle_hash != scenario.bundle_hash() {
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
        // Step 4: non-empty steps, zero interior EndTurn.
        let Some((_, leading_steps)) = bundle.steps.split_last() else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "PBEM bundle steps must not be empty",
            ));
        };
        if leading_steps
            .iter()
            .any(|step| matches!(step, ProtocolReplayStep::EndTurn {}))
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "PBEM bundle must not contain interior EndTurn steps",
            ));
        }
        // Step 5: recompute chain_hash BEFORE idempotency and replay.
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
        // Step 6: turn_seq bounds and idempotency check.
        if header.turn_seq == 0 {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "PBEM bundle turn_seq must be >= 1",
            ));
        }
        if header.turn_seq <= self.current_turn_seq {
            let Some(existing_record) = self.turn_records.get((header.turn_seq - 1) as usize)
            else {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::IdempotencyConflict,
                    "committed turn record missing for duplicate turn_seq",
                ));
            };
            return if bundle_matches_committed_record(
                &self.match_id,
                scenario.bundle_hash(),
                bundle,
                existing_record,
            ) {
                Ok(ImportBundleOutcome::AlreadyApplied)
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
        if header.turn_seq != next_turn_seq {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "PBEM bundle turn_seq skips ahead of next expected turn",
            ));
        }
        // Step 7: next-turn preconditions.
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
        let current_state_hash = self.engine.state_hash();
        if header.prev_state_hash != current_state_hash {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::StateHashMismatch,
                "PBEM bundle prev_state_hash does not match current session state hash",
            ));
        }
        // Step 8: clean-checkpoint replay on a fresh engine instance for atomic commit.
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
        let replay_steps_converted: Vec<ReplayStep> =
            bundle.steps.iter().cloned().map(ReplayStep::from).collect();
        let has_trailing_end_turn = bundle
            .steps
            .last()
            .is_some_and(|step| matches!(step, ProtocolReplayStep::EndTurn {}));
        let outcome =
            replay_steps(&mut replay_engine, &replay_steps_converted).map_err(|replay_error| {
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
        // Atomic commit.
        self.engine = replay_engine;
        self.current_turn_seq = header.turn_seq;
        self.latest_chain_hash = header.chain_hash;
        self.turn_records.push(new_record);
        self.checkpoints.push(new_checkpoint);
        prune_checkpoints(&mut self.checkpoints);
        Ok(ImportBundleOutcome::Applied)
    }

    /// Decodes and atomically imports a UTF-8 JSON [`PbemTurnBundle`].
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

    /// Validates and appends a non-secret [`StaffDispatchRecord`] into the bounded FIFO window.
    pub fn record_staff_dispatch(
        &mut self,
        dispatch: StaffDispatchRecord,
    ) -> Result<(), MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
        }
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
        let scenario = self.engine.static_scenario();
        let Some(immutable_side_id) = scenario_power_side(scenario, &dispatch.major_power_id)
        else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch references unknown major power",
            ));
        };
        if dispatch.side_id != immutable_side_id {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch side_id does not match immutable major power side",
            ));
        }
        if dispatch.turn_seq <= self.current_turn_seq {
            let Some(record) = self.turn_records.get((dispatch.turn_seq - 1) as usize) else {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidBoundary,
                    "staff dispatch references missing committed turn record",
                ));
            };
            if scenario_playable_side(scenario, &dispatch.side_id) != Some(record.active_side)
                || dispatch.major_power_id != record.active_power
                || dispatch.campaign_turn != record.campaign_turn
            {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidBoundary,
                    "sealed staff dispatch attribution disagrees with committed turn record",
                ));
            }
        } else if dispatch.side_id != *self.engine.active_side_id()
            || dispatch.major_power_id != *self.engine.active_power()
            || dispatch.campaign_turn != self.engine.turn()
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "open-turn staff dispatch attribution disagrees with active power state",
            ));
        }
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

    /// Scans, parses, validates, and stores a UTF-8 JSON [`MemoryEnvelope`] bound to `caller_side`.
    pub fn set_memory_envelope_json(
        &mut self,
        caller_side: &SideId,
        raw_json: &str,
    ) -> Result<(), MatchProtocolError> {
        if self.is_poisoned() {
            return Err(poisoned_session_error());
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

    /// Reads the stored [`MemoryEnvelope`] for `(major_power_id, bank_kind)` after checking
    /// ownership against `caller_side`.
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
    pub fn all_staff_dispatches(&self) -> Result<&[StaffDispatchRecord], MatchProtocolError> {
        self.ensure_sealed_victory_protocol()?;
        Ok(&self.staff_dispatches)
    }

    /// Returns all retained verified memory envelopes in canonical order strictly after sealed
    /// campaign victory.
    pub fn all_memory_envelopes(&self) -> Result<Vec<&MemoryEnvelope>, MatchProtocolError> {
        self.ensure_sealed_victory_protocol()?;
        Ok(self.memory_envelopes.values().collect())
    }

    /// Returns `true` iff the session is unpoisoned, has zero pending steps, and has a victor.
    pub(crate) fn is_sealed_victory(&self) -> bool {
        !self.is_poisoned() && self.pending_steps.is_empty() && self.victor().is_some()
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
        if !self.pending_steps.is_empty() || self.victor().is_none() {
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

    /// Computes `chain_hash`, seals a `CommittedTurnRecord`, appends & prunes the checkpoint,
    /// and returns the matching `PbemTurnBundle`.
    #[allow(clippy::too_many_arguments)]
    fn commit_sealed_turn(
        &mut self,
        next_turn_seq: u32,
        campaign_turn: u32,
        active_side: PlayableSide,
        active_power: MajorPowerId,
        idempotency_key: String,
        prev_state_hash: WorldStateHash,
        post_state_hash: WorldStateHash,
        steps: Vec<ProtocolReplayStep>,
    ) -> Result<PbemTurnBundle, MatchProtocolError> {
        let prev_chain_hash = self.latest_chain_hash;
        let chain_hash = compute_turn_chain_hash(TurnChainLinkInput {
            prev_chain_hash,
            turn_seq: next_turn_seq,
            campaign_turn,
            active_side,
            active_power: &active_power,
            idempotency_key: &idempotency_key,
            prev_state_hash,
            post_state_hash,
            steps: &steps,
        })?;
        let world = self.engine.world().map_err(map_turn_engine_error)?;
        let checkpoint = RetainedCheckpoint {
            turn_seq: next_turn_seq,
            state_hash: post_state_hash,
            dynamic_state: world.to_dynamic_state(),
        };
        let record = CommittedTurnRecord {
            turn_seq: next_turn_seq,
            campaign_turn,
            active_side,
            active_power,
            idempotency_key,
            prev_state_hash,
            post_state_hash,
            prev_chain_hash,
            chain_hash,
            steps,
        };
        validate_step_list_structure(&record.steps, self.engine.victor().is_none())?;
        let bundle = bundle_from_record(
            &self.match_id,
            self.engine.static_scenario().bundle_hash(),
            &record,
        );
        self.current_turn_seq = next_turn_seq;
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

impl SimulationEngine for RecordingSimulationEngine<'_> {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.session.engine.static_scenario()
    }

    fn role_topology(&self) -> &RoleTopology {
        self.session.engine.role_topology()
    }

    fn turn(&self) -> u32 {
        self.session.engine.turn()
    }

    fn active_side(&self) -> PlayableSide {
        self.session.engine.active_side()
    }

    fn active_side_id(&self) -> &SideId {
        self.session.engine.active_side_id()
    }

    fn active_power(&self) -> &MajorPowerId {
        self.session.engine.active_power()
    }

    fn victor(&self) -> Option<PlayableSide> {
        self.session.engine.victor()
    }

    fn stage(&self) -> TurnExecutionStage {
        self.session.engine.stage()
    }

    fn state_hash(&self) -> WorldStateHash {
        self.session.engine.state_hash()
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        self.session.active_fow_view()
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.session.fow_view(side)
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.session
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.session.render_slice(side, viewport)
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.session.stage2_validation_view()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.session.observer_view()
    }

    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.session.observer_render_slice(viewport)
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.session.turn_event_log(side)
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.session.combat_reports(side)
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.session.begin_stage2()
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.session.finish_stage2()
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        self.session.validate_action(action)
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        self.session.apply_action(action)
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        ensure_live_mutable_fow(&self.session.engine)?;
        Err(FowError {
            code: FowErrorCode::StageViolation,
            message: "unkeyed end_turn is rejected on RecordingSimulationEngine",
        })
    }
}
