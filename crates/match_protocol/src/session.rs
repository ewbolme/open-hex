//! Transport-agnostic live [`MatchSession`] boundary isolating `TurnEngine`, recording
//! [`ProtocolReplayStep`] history, enforcing `TurnStart`/sealed-terminal boundaries, handling
//! `PBEM` bundle exchange, and guarding faction-scoped dispatches and memories (`G-2`..`G-5`,
//! `G-7`, `INV-1`..`INV-5`).

use std::collections::BTreeMap;
use std::sync::Arc;

use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, EndTurnResult, FowError, FowView,
    ObserverView, RenderSlice, SimulationEngine, Stage2ValidationView, TheaterFowSlice,
    TurnEventLog, TurnExecutionStage, ValidationError,
};
use sim_core::{
    CommandNodeId, DigestHex, HexRect, MajorPowerId, MemoryBankKind, MemoryEnvelope, PlayableSide,
    RoleTopology, SideId, StaticScenario, TurnAction, WorldStateHash,
};
use turn_engine::TurnEngine;

use crate::error::{
    MatchProtocolError, red_stub_error, red_stub_fow_error, red_stub_validation_error,
};
use crate::wire::{
    CommittedTurnRecord, ImportBundleOutcome, PbemTurnBundle, ProtocolReplayStep,
    RetainedCheckpoint, SaveHeader, StaffDispatchRecord,
};

/// Transport-agnostic match session owning a private [`TurnEngine`], hash-chain history, bounded
/// clean checkpoints, sliding-window staff dispatches, and verified faction memory envelopes.
#[derive(Debug)]
#[allow(dead_code)]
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

impl MatchSession {
    /// Creates a new [`MatchSession`] from pre-validated `scenario`, `match_id`, and `match_seed`.
    ///
    /// Validates `match_id` grammar/caps and `CINV-3`, initializes `TurnEngine`, computes the
    /// Turn-0 `initial_state_hash` and genesis `chain_hash`, and stores the Turn-0 checkpoint.
    ///
    /// # Errors
    ///
    /// Returns [`crate::MatchProtocolErrorCode::InvalidFormat`],
    /// [`crate::MatchProtocolErrorCode::CredentialRejected`], or
    /// [`crate::MatchProtocolErrorCode::EngineError`].
    pub fn new(
        _scenario: Arc<StaticScenario>,
        _match_id: impl Into<String>,
        _match_seed: u64,
    ) -> Result<Self, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Decodes, verifies, and restores a [`MatchSession`] from framed `OHSV` `save_bytes`.
    ///
    /// Rebuilding `TurnEngine` from the latest verified checkpoint resets `FowTracker`
    /// `state_revision` counters back to `1`.
    ///
    /// # Errors
    ///
    /// Enforces `design.md` §2.4 `SaveContainer` validation steps 1–13 with zero partial state.
    pub fn from_save_bytes(
        _scenario: Arc<StaticScenario>,
        _save_bytes: &[u8],
    ) -> Result<Self, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Inspects and validates the uncompressed [`SaveHeader`] of `save_bytes` in `O(1)` without
    /// decompressing `SaveBody`.
    ///
    /// # Errors
    ///
    /// Enforces `design.md` §2.4 `SaveContainer` steps 1–4.
    pub fn inspect_save_header(_save_bytes: &[u8]) -> Result<SaveHeader, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Serializes the current session into a framed, deflate-compressed `OHSV` save container.
    ///
    /// Requires an unpoisoned session at a clean `TurnStart` or sealed-terminal boundary with zero
    /// pending steps, zero unsealed dispatches, and no transient `combat_support`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::MatchProtocolErrorCode::SessionPoisoned`],
    /// [`crate::MatchProtocolErrorCode::InvalidBoundary`],
    /// [`crate::MatchProtocolErrorCode::InvalidFormat`],
    /// [`crate::MatchProtocolErrorCode::SerializationError`], or
    /// [`crate::MatchProtocolErrorCode::CompressionError`].
    pub fn to_save_bytes(&self) -> Result<Vec<u8>, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Returns a scoped [`SimulationEngine`] adapter that records successful `begin_stage2`,
    /// `finish_stage2`, and `apply_action` steps while rejecting unkeyed `end_turn()`.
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
    ///
    /// # Errors
    ///
    /// Maps `TurnEngineError`: `SessionPoisoned -> SessionPoisoned`,
    /// `Fow(StageViolation) -> InvalidBoundary`, and other errors to `EngineError`.
    pub fn victory_points(&self) -> Result<(i64, i64), MatchProtocolError> {
        Err(red_stub_error())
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
    pub fn fow_view(&self, _side: &SideId) -> Result<FowView, FowError> {
        Err(red_stub_fow_error())
    }

    /// Returns the cached active-side [`FowView`].
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn active_fow_view(&self) -> Result<&FowView, FowError> {
        Err(red_stub_fow_error())
    }

    /// Projects a dynamically AO-bounded [`TheaterFowSlice`] for `side`, `major_power_id`, and
    /// `theater_node_id`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn theater_fow_slice(
        &self,
        _side: &SideId,
        _major_power_id: &MajorPowerId,
        _theater_node_id: &CommandNodeId,
        _ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        Err(red_stub_fow_error())
    }

    /// Projects a viewport-bounded faction [`RenderSlice`] intersecting `viewport` for `side`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn render_slice(
        &self,
        _side: &SideId,
        _viewport: HexRect,
    ) -> Result<RenderSlice, FowError> {
        Err(red_stub_fow_error())
    }

    /// Returns the Stage 2 map-frozen composite [`Stage2ValidationView`].
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        Err(red_stub_fow_error())
    }

    /// Projects a live unmasked [`ObserverView`] gated strictly behind sealed campaign victory.
    ///
    /// # Errors
    ///
    /// Returns [`fog_of_war::FowErrorCode::ObserverNotAllowed`] whenever the session is poisoned,
    /// has unsealed pending steps, or has no declared victor.
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        Err(red_stub_fow_error())
    }

    /// Projects a live unmasked viewport [`RenderSlice`] gated strictly behind sealed victory.
    ///
    /// # Errors
    ///
    /// Returns [`fog_of_war::FowErrorCode::ObserverNotAllowed`] whenever the session is poisoned,
    /// has unsealed pending steps, or has no declared victor.
    pub fn observer_render_slice(&self, _viewport: HexRect) -> Result<RenderSlice, FowError> {
        Err(red_stub_fow_error())
    }

    /// Returns `side`'s eagerly filtered [`TurnEventLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn turn_event_log(&self, _side: &SideId) -> Result<TurnEventLog, FowError> {
        Err(red_stub_fow_error())
    }

    /// Returns `side`'s eagerly filtered [`CombatReportLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from the underlying simulation engine.
    pub fn combat_reports(&self, _side: &SideId) -> Result<CombatReportLog, FowError> {
        Err(red_stub_fow_error())
    }

    /// Validates `action` read-only without cloning or mutating world state.
    ///
    /// # Errors
    ///
    /// Preserves typed [`ValidationError`] codes from the underlying simulation engine.
    pub fn validate_action(&self, _action: &TurnAction) -> Result<(), ValidationError> {
        Err(red_stub_validation_error())
    }

    /// Enters `TurnExecutionStage::Stage2Strategic` and records `ProtocolReplayStep::BeginStage2`
    /// on success.
    ///
    /// # Errors
    ///
    /// Returns `FowErrorCode::StageViolation` when poisoned, `FowErrorCode::MatchEnded` whenever
    /// `victor().is_some()`, or typed `FowError` from the underlying engine.
    pub fn begin_stage2(&mut self) -> Result<(), FowError> {
        Err(red_stub_fow_error())
    }

    /// Exits `TurnExecutionStage::Stage2Strategic` and records `ProtocolReplayStep::FinishStage2`
    /// on success.
    ///
    /// # Errors
    ///
    /// Returns `FowErrorCode::StageViolation` when poisoned, `FowErrorCode::MatchEnded` whenever
    /// `victor().is_some()`, or typed `FowError` from the underlying engine.
    pub fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        Err(red_stub_fow_error())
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
        _action: &TurnAction,
    ) -> Result<ApplyActionResult, ApplyActionError> {
        Err(ApplyActionError::Engine(red_stub_fow_error()))
    }

    /// Completes the active major power's turn, seals the `CommittedTurnRecord` and hash-chain
    /// link with `idempotency_key`, captures a pruned `TurnStart` checkpoint, and returns
    /// `(EndTurnResult, PbemTurnBundle)`.
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned`, `InvalidBoundary`, `InvalidFormat`, `CredentialRejected`,
    /// `IntegerOverflow`, or `EngineError`.
    pub fn end_turn(
        &mut self,
        _idempotency_key: impl Into<String>,
    ) -> Result<(EndTurnResult, PbemTurnBundle), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Seals an unsealed mid-turn victory directly from recorded `pending_steps` without calling
    /// `TurnEngine::end_turn()` or appending a trailing `EndTurn` step.
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned`, `InvalidBoundary`, `InvalidFormat`, `CredentialRejected`, or
    /// `IntegerOverflow`.
    pub fn seal_terminal_turn(
        &mut self,
        _idempotency_key: impl Into<String>,
    ) -> Result<PbemTurnBundle, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Recovers a poisoned session back to the latest verified checkpoint, clearing pending steps,
    /// discarding unsealed dispatches, and resetting `FowTracker` `state_revision` counters to `1`.
    ///
    /// # Errors
    ///
    /// Fails closed with `InvalidBoundary` (zero mutation) when the session is not poisoned.
    pub fn recover_last_clean_turn(&mut self) -> Result<(), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Exports the sealed single-turn delta [`PbemTurnBundle`] for `turn_seq`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::MatchProtocolErrorCode::UnknownTurn`] when `turn_seq` is not committed.
    pub fn export_turn_bundle(&self, _turn_seq: u32) -> Result<PbemTurnBundle, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Encodes `bundle` as strict compact canonical UTF-8 JSON bounded by `MAX_PBEM_BUNDLE_BYTES`.
    ///
    /// # Errors
    ///
    /// Returns `InvalidFormat`, `CredentialRejected`, or `SerializationError`.
    pub fn encode_turn_bundle_json(_bundle: &PbemTurnBundle) -> Result<String, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Decodes and validates a UTF-8 JSON `PbemTurnBundle` per `design.md` §2.4 Step 2 precedence.
    ///
    /// # Errors
    ///
    /// Returns `InvalidFormat`, `CredentialRejected`, `IncompatibleVersion`, or
    /// `SerializationError`.
    pub fn decode_turn_bundle_json(_raw_json: &str) -> Result<PbemTurnBundle, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Validates and atomically imports a deserialized [`PbemTurnBundle`] per `design.md` §2.4
    /// steps 1 and 3–8.
    ///
    /// # Errors
    ///
    /// Leaves `MatchSession` byte-identical on any failure.
    pub fn import_turn_bundle(
        &mut self,
        _bundle: &PbemTurnBundle,
    ) -> Result<ImportBundleOutcome, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Decodes and atomically imports a UTF-8 JSON [`PbemTurnBundle`] per `design.md` §2.4 steps
    /// 1–8.
    ///
    /// # Errors
    ///
    /// Leaves `MatchSession` byte-identical on any failure.
    pub fn import_turn_bundle_json(
        &mut self,
        _raw_json: &str,
    ) -> Result<ImportBundleOutcome, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Validates and appends a non-secret [`StaffDispatchRecord`] into the bounded FIFO sliding
    /// window (`<= MAX_RETAINED_STAFF_DISPATCHES`).
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned`, `IntegerOverflow`, `InvalidBoundary`, `InvalidFormat`, or
    /// `CredentialRejected`.
    pub fn record_staff_dispatch(
        &mut self,
        _dispatch: StaffDispatchRecord,
    ) -> Result<(), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Returns retained staff dispatch records filtered strictly to `side_id` (`CINV-2`).
    pub fn staff_dispatches_for_side(&self, _side_id: &SideId) -> Vec<&StaffDispatchRecord> {
        Vec::new()
    }

    /// Validates and stores a faction-scoped [`MemoryEnvelope`] bound to `caller_side`.
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned`, `InvalidBoundary`, `MemoryDigestMismatch`,
    /// `IncompatibleVersion`, `InvalidFormat`, `CredentialRejected`, or `SerializationError`.
    pub fn set_memory_envelope(
        &mut self,
        _caller_side: &SideId,
        _envelope: MemoryEnvelope,
    ) -> Result<(), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Scans, parses, validates, and stores a UTF-8 JSON [`MemoryEnvelope`] bound to
    /// `caller_side`.
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned`, `CredentialRejected`, `SerializationError`, `InvalidBoundary`,
    /// `MemoryDigestMismatch`, `IncompatibleVersion`, or `InvalidFormat`.
    pub fn set_memory_envelope_json(
        &mut self,
        _caller_side: &SideId,
        _raw_json: &str,
    ) -> Result<(), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Reads the stored [`MemoryEnvelope`] for `(major_power_id, bank_kind)` after verifying
    /// `major_power_id` belongs to `caller_side`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::MatchProtocolErrorCode::InvalidBoundary`] on unknown power or side
    /// mismatch.
    pub fn memory_envelope(
        &self,
        _caller_side: &SideId,
        _major_power_id: &MajorPowerId,
        _bank_kind: MemoryBankKind,
    ) -> Result<Option<&MemoryEnvelope>, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Returns all retained staff dispatches across sides strictly after sealed campaign victory.
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned` when poisoned or `InvalidBoundary` when unsealed or non-terminal.
    pub fn all_staff_dispatches(&self) -> Result<&[StaffDispatchRecord], MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Returns all retained verified memory envelopes across sides in canonical
    /// `(major_power_id, bank_kind)` order strictly after sealed campaign victory.
    ///
    /// # Errors
    ///
    /// Returns `SessionPoisoned` when poisoned or `InvalidBoundary` when unsealed or non-terminal.
    pub fn all_memory_envelopes(&self) -> Result<Vec<&MemoryEnvelope>, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// White-box test hook overriding `current_turn_seq` to exercise `u32::MAX` overflow guards.
    #[cfg(test)]
    pub(crate) fn set_current_turn_seq_for_test(&mut self, turn_seq: u32) {
        self.current_turn_seq = turn_seq;
    }

    /// White-box test hook replacing the private engine world to test stale `combat_support`
    /// rejection in `to_save_bytes`.
    #[cfg(test)]
    pub(crate) fn replace_engine_world_for_test(&mut self, world: sim_core::WorldState) {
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
        Err(red_stub_fow_error())
    }

    fn fow_view(&self, _side: &SideId) -> Result<FowView, FowError> {
        Err(red_stub_fow_error())
    }

    fn theater_fow_slice(
        &self,
        _side: &SideId,
        _major_power_id: &MajorPowerId,
        _theater_node_id: &CommandNodeId,
        _ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        Err(red_stub_fow_error())
    }

    fn render_slice(&self, _side: &SideId, _viewport: HexRect) -> Result<RenderSlice, FowError> {
        Err(red_stub_fow_error())
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        Err(red_stub_fow_error())
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        Err(red_stub_fow_error())
    }

    fn observer_render_slice(&self, _viewport: HexRect) -> Result<RenderSlice, FowError> {
        Err(red_stub_fow_error())
    }

    fn turn_event_log(&self, _side: &SideId) -> Result<TurnEventLog, FowError> {
        Err(red_stub_fow_error())
    }

    fn combat_reports(&self, _side: &SideId) -> Result<CombatReportLog, FowError> {
        Err(red_stub_fow_error())
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        Err(red_stub_fow_error())
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        Err(red_stub_fow_error())
    }

    fn validate_action(&self, _action: &TurnAction) -> Result<(), ValidationError> {
        Err(red_stub_validation_error())
    }

    fn apply_action(
        &mut self,
        _action: &TurnAction,
    ) -> Result<ApplyActionResult, ApplyActionError> {
        Err(ApplyActionError::Engine(red_stub_fow_error()))
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        Err(red_stub_fow_error())
    }
}
