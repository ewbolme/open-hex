//! Strictly read-only keyframed [`ReplaySession`] owning one unified `max_cache_bytes`-bounded
//! LRU keyframe cache and acting as the sole architectural minter of
//! [`fog_of_war::ReplayObserverSession`] (`G-6`, `INV-1`, `INV-2`, `RSK-083`, `RSK-134`).

use std::sync::Arc;

use fog_of_war::{FowError, FowView, ObserverView, RenderSlice, ReplayObserverSession};
use sim_core::{
    HexRect, MajorPowerId, MemoryBankKind, MemoryEnvelope, PlayableSide, RoleTopology, SideId,
    StaticScenario, WorldStateHash,
};

use crate::error::{MatchProtocolError, red_stub_error, red_stub_fow_error};
use crate::session::MatchSession;
use crate::wire::{ReplayCacheStats, StaffDispatchRecord};

/// Strictly read-only keyframed replay observer session with bounded unified LRU memory accounting.
#[derive(Debug)]
#[allow(dead_code)]
pub struct ReplaySession {
    /// Immutable scenario shared across deterministic Turn-0 regeneration and action-only replay.
    scenario: Arc<StaticScenario>,
    /// Match identifier from the source save container or completed session.
    match_id: String,
    /// Canonical `u64` match PRNG seed.
    match_seed: u64,
    /// Highest committed `turn_seq` reachable by this replay session.
    latest_turn_seq: u32,
    /// Current cursor position in `0..=latest_turn_seq`.
    current_turn_seq: u32,
    /// Owned read-only replay observer session exposing pre-terminal unmasked projections.
    observer: ReplayObserverSession,
    /// Retained validated staff dispatches accessible across sides in replay mode.
    staff_dispatches: Vec<StaffDispatchRecord>,
    /// Retained validated memory envelopes sorted canonically by `(major_power_id, bank_kind)`.
    memory_envelopes: Vec<MemoryEnvelope>,
    /// Configured byte ceiling for the unified LRU keyframe cache.
    max_cache_bytes: u64,
}

impl ReplaySession {
    /// Validates `save_bytes` through `design.md` §2.4 steps 1–13 and opens a read-only
    /// [`ReplaySession`] at `current_turn_seq == 0` with unified LRU byte ceiling
    /// `max_cache_bytes`.
    ///
    /// # Errors
    ///
    /// Returns any `SaveContainer` validation error from steps 1–13 or `EngineError`.
    pub fn from_save_bytes(
        _scenario: Arc<StaticScenario>,
        _save_bytes: &[u8],
        _max_cache_bytes: u64,
    ) -> Result<Self, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Opens a read-only [`ReplaySession`] at `current_turn_seq == 0` from a sealed victorious
    /// [`MatchSession`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::MatchProtocolErrorCode::SessionPoisoned`] if `session` is poisoned, or
    /// [`crate::MatchProtocolErrorCode::InvalidBoundary`] if `session` is non-terminal, has
    /// unsealed pending steps, or contains any unsealed dispatch (`turn_seq > current_turn_seq`).
    pub fn from_completed_session(
        _session: &MatchSession,
        _max_cache_bytes: u64,
    ) -> Result<Self, MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Moves the replay cursor to `turn_seq` using cached keyframes or deterministic action-only
    /// `turn_engine::replay_steps`, updating unified LRU stats only on atomic commit.
    ///
    /// # Errors
    ///
    /// Returns `ReplayTurnOutOfRange`, `InvalidBoundary`, `StateHashMismatch`, `IntegerOverflow`,
    /// `ScenarioMismatch`, or `EngineError` with zero mutation to cursor, stats, cache, or
    /// observer snapshot.
    pub fn jump_to_turn(&mut self, _turn_seq: u32) -> Result<(), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Advances the replay cursor by one power turn (`current_turn_seq + 1`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::MatchProtocolErrorCode::ReplayTurnOutOfRange`] when already at
    /// `latest_turn_seq`, or any error from [`Self::jump_to_turn`].
    pub fn step_forward(&mut self) -> Result<(), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Moves the replay cursor backward by one power turn (`current_turn_seq - 1`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::MatchProtocolErrorCode::ReplayTurnOutOfRange`] when already at `0`, or
    /// any error from [`Self::jump_to_turn`].
    pub fn step_backward(&mut self) -> Result<(), MatchProtocolError> {
        Err(red_stub_error())
    }

    /// Returns current unified LRU keyframe cache accounting statistics.
    pub const fn cache_stats(&self) -> ReplayCacheStats {
        ReplayCacheStats {
            entries: 0,
            cached_bytes: 0,
            max_cache_bytes: self.max_cache_bytes,
            hits: 0,
            misses: 0,
        }
    }

    /// Returns the match identifier string.
    pub fn match_id(&self) -> &str {
        &self.match_id
    }

    /// Returns the canonical `u64` deterministic match PRNG seed.
    pub const fn match_seed(&self) -> u64 {
        self.match_seed
    }

    /// Returns the coordinate-free derived [`RoleTopology`] at the loaded cursor snapshot.
    pub fn role_topology(&self) -> &RoleTopology {
        self.observer.role_topology()
    }

    /// Returns the highest sealed power-turn sequence number present in this replay.
    pub const fn latest_turn_seq(&self) -> u32 {
        self.latest_turn_seq
    }

    /// Returns the current replay cursor position in `0..=latest_turn_seq`.
    pub const fn current_turn_seq(&self) -> u32 {
        self.current_turn_seq
    }

    /// Returns the 1-based campaign calendar turn at `current_turn_seq`.
    pub fn turn(&self) -> u32 {
        self.observer.turn()
    }

    /// Returns the active playable side at `current_turn_seq`.
    pub fn active_side(&self) -> PlayableSide {
        self.observer.active_side()
    }

    /// Returns the active major power identifier at `current_turn_seq`.
    pub fn active_power(&self) -> &MajorPowerId {
        self.observer.active_power()
    }

    /// Returns the campaign victor at `current_turn_seq` (not the final save header victor).
    pub fn victor(&self) -> Option<PlayableSide> {
        self.observer.victor()
    }

    /// Computes the canonical [`WorldStateHash`] at `current_turn_seq`.
    pub fn state_hash(&self) -> WorldStateHash {
        self.observer.state_hash()
    }

    /// Returns all retained validated staff dispatches across sides.
    pub fn staff_dispatches(&self) -> &[StaffDispatchRecord] {
        &self.staff_dispatches
    }

    /// Returns retained validated staff dispatches filtered to `side_id`.
    pub fn staff_dispatches_for_side(&self, _side_id: &SideId) -> Vec<&StaffDispatchRecord> {
        Vec::new()
    }

    /// Returns all retained validated memory envelopes across sides in canonical order.
    pub fn memory_envelopes(&self) -> &[MemoryEnvelope] {
        &self.memory_envelopes
    }

    /// Looks up a retained validated memory envelope for `(major_power_id, bank_kind)`.
    pub fn memory_envelope(
        &self,
        _major_power_id: &MajorPowerId,
        _bank_kind: MemoryBankKind,
    ) -> Option<&MemoryEnvelope> {
        None
    }

    /// Projects an unmasked full-map [`ObserverView`] at `current_turn_seq`, including pre-terminal
    /// snapshots (`RSK-134`).
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::observer_view`].
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        Err(red_stub_fow_error())
    }

    /// Projects an unmasked viewport-bounded [`RenderSlice`] at `current_turn_seq`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::observer_render_slice`].
    pub fn observer_render_slice(&self, _viewport: HexRect) -> Result<RenderSlice, FowError> {
        Err(red_stub_fow_error())
    }

    /// Projects a faction-scoped [`FowView`] for `side` at `current_turn_seq`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::fow_view`].
    pub fn fow_view(&self, _side: &SideId) -> Result<FowView, FowError> {
        Err(red_stub_fow_error())
    }

    /// Projects a faction-scoped viewport-bounded [`RenderSlice`] for `side` at `current_turn_seq`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::render_slice`].
    pub fn render_slice(
        &self,
        _side: &SideId,
        _viewport: HexRect,
    ) -> Result<RenderSlice, FowError> {
        Err(red_stub_fow_error())
    }
}
