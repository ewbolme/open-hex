//! Strictly read-only keyframed [`ReplaySession`] owning one unified `max_cache_bytes`-bounded
//! LRU keyframe cache and acting as the sole architectural minter of
//! [`fog_of_war::ReplayObserverSession`] (`G-6`, `INV-1`, `INV-2`, `RSK-083`, `RSK-134`).

use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;

use fog_of_war::{
    FowError, FowView, ObserverView, RenderSlice, ReplayObserverSession, SimulationEngine,
};
use serde::Serialize;
use sim_core::{
    HexRect, MajorPowerId, MemoryBankKind, MemoryEnvelope, PlayableSide, RoleTopology, SideId,
    StaticScenario, WorldDynamicState, WorldState, WorldStateHash,
};
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

use crate::error::{MatchProtocolError, MatchProtocolErrorCode, map_replay_snapshot_error};
use crate::save_validation::decode_save_container;
use crate::session::MatchSession;
use crate::wire::{CommittedTurnRecord, ReplayCacheStats, RetainedCheckpoint, StaffDispatchRecord};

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
        let chunk_length = u64::try_from(buffer.len()).map_err(|_| {
            self.overflowed = true;
            io::Error::other("byte length overflow")
        })?;
        self.count = self.count.checked_add(chunk_length).ok_or_else(|| {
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
fn measure_canonical_json_bytes<T: Serialize>(value: &T) -> Result<u64, MatchProtocolError> {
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

/// Checks and returns `clock + increment`, returning `IntegerOverflow` on `u64::MAX` exhaustion.
fn checked_lru_clock(clock: u64, increment: u64) -> Result<u64, MatchProtocolError> {
    clock.checked_add(increment).ok_or_else(|| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "replay LRU clock overflowed u64",
        )
    })
}

/// One cached `WorldDynamicState` keyframe entry inside the unified LRU cache.
#[derive(Debug, Clone)]
struct CachedKeyframe {
    /// Serializable dynamic world snapshot at this power-turn boundary.
    dynamic_state: WorldDynamicState,
    /// Exact canonical UTF-8 JSON byte size accounted against `max_cache_bytes`.
    byte_size: u64,
    /// Monotonic `u64` LRU recency stamp (`higher == more recently used`).
    last_used: u64,
}

/// Reconstructed target state returned by a cache-miss action-only replay before final commit.
struct ReplayMissOutcome {
    /// Reconstructed target authoritative world state.
    target_world: WorldState,
    /// Serializable dynamic snapshot of `target_world`.
    target_dynamic_state: WorldDynamicState,
    /// Exact canonical JSON byte size of `target_dynamic_state`.
    target_byte_size: u64,
    /// Optional base cache key used to start partial replay.
    touched_base_key: Option<u32>,
}

/// Strictly read-only keyframed replay observer session with bounded unified LRU memory accounting.
#[derive(Debug)]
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
    /// Contiguous verified sealed turn records (`1..=latest_turn_seq`).
    turn_records: Vec<CommittedTurnRecord>,
    /// Owned read-only replay observer session exposing pre-terminal unmasked projections.
    observer: ReplayObserverSession,
    /// Retained validated staff dispatches accessible across sides in replay mode.
    staff_dispatches: Vec<StaffDispatchRecord>,
    /// Retained validated memory envelopes sorted canonically by `(major_power_id, bank_kind)`.
    memory_envelopes: Vec<MemoryEnvelope>,
    /// Unified LRU cache mapping `turn_seq` to bounded `WorldDynamicState` keyframes.
    keyframes: BTreeMap<u32, CachedKeyframe>,
    /// Total canonical JSON bytes currently held inside `keyframes`.
    cached_bytes: u64,
    /// Configured byte ceiling for the unified LRU keyframe cache.
    max_cache_bytes: u64,
    /// Monotonic LRU access clock.
    lru_clock: u64,
    /// Count of exact-target keyframe cache hits.
    hits: u64,
    /// Count of partial or full replay cache misses.
    misses: u64,
}

/// Seeds `keyframes` non-evictingly with priority `0`, `latest` (deduplicated), then remaining
/// retained checkpoints in descending `turn_seq` order, assigning initial recency in reverse
/// priority order so `latest > 0 > descending`.
fn seed_unified_lru_cache(
    checkpoints: &[RetainedCheckpoint],
    latest_turn_seq: u32,
    max_cache_bytes: u64,
) -> Result<(BTreeMap<u32, CachedKeyframe>, u64, u64), MatchProtocolError> {
    let mut priority_order: Vec<&RetainedCheckpoint> = Vec::with_capacity(checkpoints.len());
    if let Some(genesis_checkpoint) = checkpoints.iter().find(|entry| entry.turn_seq == 0) {
        priority_order.push(genesis_checkpoint);
    }
    if latest_turn_seq != 0
        && let Some(latest_checkpoint) = checkpoints
            .iter()
            .find(|entry| entry.turn_seq == latest_turn_seq)
    {
        priority_order.push(latest_checkpoint);
    }
    for checkpoint in checkpoints.iter().rev() {
        if checkpoint.turn_seq != 0 && checkpoint.turn_seq != latest_turn_seq {
            priority_order.push(checkpoint);
        }
    }

    let mut admitted_zero: Option<(&RetainedCheckpoint, u64)> = None;
    let mut admitted_latest: Option<(&RetainedCheckpoint, u64)> = None;
    let mut admitted_interiors: Vec<(&RetainedCheckpoint, u64)> = Vec::new();
    let mut cached_bytes = 0u64;
    for checkpoint in priority_order {
        let byte_size = measure_canonical_json_bytes(&checkpoint.dynamic_state)?;
        if let Some(next_total) = cached_bytes.checked_add(byte_size)
            && next_total <= max_cache_bytes
        {
            cached_bytes = next_total;
            if checkpoint.turn_seq == 0 {
                admitted_zero = Some((checkpoint, byte_size));
            } else if checkpoint.turn_seq == latest_turn_seq {
                admitted_latest = Some((checkpoint, byte_size));
            } else {
                admitted_interiors.push((checkpoint, byte_size));
            }
        }
    }

    // Assign ascending monotonic recency so admitted endpoints outrank interiors:
    // lowest interior < ... < highest interior < 0 < latest.
    let mut keyframes = BTreeMap::new();
    let mut lru_clock = 0u64;
    for (checkpoint, byte_size) in admitted_interiors
        .into_iter()
        .rev()
        .chain(admitted_zero)
        .chain(admitted_latest)
    {
        lru_clock = checked_lru_clock(lru_clock, 1)?;
        keyframes.insert(
            checkpoint.turn_seq,
            CachedKeyframe {
                dynamic_state: checkpoint.dynamic_state.clone(),
                byte_size,
                last_used: lru_clock,
            },
        );
    }
    Ok((keyframes, cached_bytes, lru_clock))
}

/// Constructs a Turn-0 genesis [`TurnEngine`] deterministically from `scenario` and `match_seed`.
fn build_genesis_engine(
    scenario: &Arc<StaticScenario>,
    match_seed: u64,
) -> Result<TurnEngine, MatchProtocolError> {
    TurnEngine::from_static_scenario(scenario.clone(), match_seed).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::EngineError,
            "failed to regenerate Turn-0 state for replay",
        )
    })
}

impl ReplaySession {
    /// Validates `save_bytes` through `design.md` §2.4 steps 1–13 and opens a read-only
    /// [`ReplaySession`] positioned at `current_turn_seq == 0` with unified LRU byte ceiling
    /// `max_cache_bytes`.
    ///
    /// # Errors
    ///
    /// Returns any `SaveContainer` validation error from steps 1–13, `IntegerOverflow`, or
    /// `EngineError`.
    pub fn from_save_bytes(
        scenario: Arc<StaticScenario>,
        save_bytes: &[u8],
        max_cache_bytes: u64,
    ) -> Result<Self, MatchProtocolError> {
        let decoded = decode_save_container(&scenario, save_bytes)?;
        let memory_envelopes: Vec<MemoryEnvelope> =
            decoded.memory_envelopes.into_values().collect();
        Self::build_from_parts(
            scenario,
            decoded.header.match_id,
            decoded.match_seed,
            decoded.header.turn_seq,
            decoded.turn_records,
            &decoded.checkpoints,
            decoded.staff_dispatches,
            memory_envelopes,
            max_cache_bytes,
        )
    }

    /// Opens a read-only [`ReplaySession`] positioned at `current_turn_seq == 0` from a sealed
    /// victorious [`MatchSession`].
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::SessionPoisoned`] if `session` is poisoned, or
    /// [`MatchProtocolErrorCode::InvalidBoundary`] if `session` is non-terminal, has unsealed
    /// pending steps, or contains any unsealed dispatch (`turn_seq > current_turn_seq`).
    pub fn from_completed_session(
        session: &MatchSession,
        max_cache_bytes: u64,
    ) -> Result<Self, MatchProtocolError> {
        session.ensure_sealed_victory_protocol()?;
        let latest_turn_seq = session.current_turn_seq();
        if session
            .staff_dispatches_slice()
            .iter()
            .any(|dispatch| dispatch.turn_seq > latest_turn_seq)
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "completed session contains unsealed staff dispatches",
            ));
        }
        Self::build_from_parts(
            session.static_scenario().clone(),
            session.match_id().to_owned(),
            session.match_seed(),
            latest_turn_seq,
            session.turn_records().to_vec(),
            session.checkpoints(),
            session.staff_dispatches_slice().to_vec(),
            session.memory_envelopes_vec(),
            max_cache_bytes,
        )
    }

    /// Moves the replay cursor to `turn_seq` using cached keyframes or deterministic action-only
    /// `turn_engine::replay_steps`. Calling `jump_to_turn(self.current_turn_seq())` is a no-op that
    /// leaves stats, LRU recency, cache contents, and the observer snapshot unchanged.
    ///
    /// # Errors
    ///
    /// Returns `ReplayTurnOutOfRange`, `InvalidBoundary`, `StateHashMismatch`,
    /// `ScenarioMismatch`, `IntegerOverflow`, or `EngineError` with zero mutation to cursor,
    /// cache, stats, or observer snapshot.
    pub fn jump_to_turn(&mut self, turn_seq: u32) -> Result<(), MatchProtocolError> {
        if turn_seq > self.latest_turn_seq {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::ReplayTurnOutOfRange,
                "requested replay turn_seq exceeds latest committed turn",
            ));
        }
        if turn_seq == self.current_turn_seq {
            return Ok(());
        }
        if let Some(exact_entry) = self.keyframes.get(&turn_seq) {
            return self.commit_exact_hit(turn_seq, exact_entry.dynamic_state.clone());
        }
        let outcome = self.reconstruct_target_on_miss(turn_seq)?;
        self.commit_target_miss(turn_seq, outcome)
    }

    /// Advances the replay cursor by one power turn (`current_turn_seq + 1`).
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::ReplayTurnOutOfRange`] when already at
    /// `latest_turn_seq`, or any error from [`Self::jump_to_turn`].
    pub fn step_forward(&mut self) -> Result<(), MatchProtocolError> {
        let next_turn_seq = self.current_turn_seq.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::ReplayTurnOutOfRange,
                "cannot step replay forward past u32::MAX",
            )
        })?;
        self.jump_to_turn(next_turn_seq)
    }

    /// Moves the replay cursor backward by one power turn (`current_turn_seq - 1`).
    ///
    /// # Errors
    ///
    /// Returns [`MatchProtocolErrorCode::ReplayTurnOutOfRange`] when already at `0`, or any
    /// error from [`Self::jump_to_turn`].
    pub fn step_backward(&mut self) -> Result<(), MatchProtocolError> {
        let previous_turn_seq = self.current_turn_seq.checked_sub(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::ReplayTurnOutOfRange,
                "cannot step replay backward before turn 0",
            )
        })?;
        self.jump_to_turn(previous_turn_seq)
    }

    /// Returns current unified LRU keyframe cache accounting statistics.
    pub fn cache_stats(&self) -> ReplayCacheStats {
        let entries = u32::try_from(self.keyframes.len()).unwrap_or(u32::MAX);
        ReplayCacheStats {
            entries,
            cached_bytes: self.cached_bytes,
            max_cache_bytes: self.max_cache_bytes,
            hits: self.hits,
            misses: self.misses,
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
    pub fn staff_dispatches_for_side(&self, side_id: &SideId) -> Vec<&StaffDispatchRecord> {
        self.staff_dispatches
            .iter()
            .filter(|dispatch| dispatch.side_id == *side_id)
            .collect()
    }

    /// Returns all retained validated memory envelopes across sides in canonical order.
    pub fn memory_envelopes(&self) -> &[MemoryEnvelope] {
        &self.memory_envelopes
    }

    /// Looks up a retained validated memory envelope for `(major_power_id, bank_kind)`.
    pub fn memory_envelope(
        &self,
        major_power_id: &MajorPowerId,
        bank_kind: MemoryBankKind,
    ) -> Option<&MemoryEnvelope> {
        self.memory_envelopes.iter().find(|envelope| {
            envelope.major_power_id == *major_power_id && envelope.bank_kind == bank_kind
        })
    }

    /// Projects an unmasked full-map [`ObserverView`] at `current_turn_seq`, including pre-terminal
    /// snapshots (`RSK-134`).
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::observer_view`].
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.observer.observer_view()
    }

    /// Projects an unmasked viewport-bounded [`RenderSlice`] at `current_turn_seq`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::observer_render_slice`].
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.observer.observer_render_slice(viewport)
    }

    /// Projects a faction-scoped [`FowView`] for `side` at `current_turn_seq`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::fow_view`].
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.observer.fow_view(side)
    }

    /// Projects a faction-scoped viewport-bounded [`RenderSlice`] for `side` at `current_turn_seq`.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FowError`] codes from [`ReplayObserverSession::render_slice`].
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.observer.render_slice(side, viewport)
    }

    /// Shared constructor seeding the unified LRU cache and Turn-0 `ReplayObserverSession`.
    #[allow(clippy::too_many_arguments)]
    fn build_from_parts(
        scenario: Arc<StaticScenario>,
        match_id: String,
        match_seed: u64,
        latest_turn_seq: u32,
        turn_records: Vec<CommittedTurnRecord>,
        checkpoints: &[RetainedCheckpoint],
        staff_dispatches: Vec<StaffDispatchRecord>,
        memory_envelopes: Vec<MemoryEnvelope>,
        max_cache_bytes: u64,
    ) -> Result<Self, MatchProtocolError> {
        let (keyframes, cached_bytes, lru_clock) =
            seed_unified_lru_cache(checkpoints, latest_turn_seq, max_cache_bytes)?;
        let turn_zero_world = match keyframes.get(&0) {
            Some(cached_zero) => {
                WorldState::from_checkpoint(scenario.clone(), cached_zero.dynamic_state.clone())
                    .map_err(|_| {
                        MatchProtocolError::new(
                            MatchProtocolErrorCode::EngineError,
                            "failed to restore cached Turn-0 replay snapshot",
                        )
                    })?
            }
            None => build_genesis_engine(&scenario, match_seed)?
                .world()
                .map_err(|_| {
                    MatchProtocolError::new(
                        MatchProtocolErrorCode::EngineError,
                        "failed to borrow regenerated Turn-0 replay world",
                    )
                })?
                .clone(),
        };
        let observer = ReplayObserverSession::from_replay_snapshot(turn_zero_world);
        Ok(Self {
            scenario,
            match_id,
            match_seed,
            latest_turn_seq,
            current_turn_seq: 0,
            turn_records,
            observer,
            staff_dispatches,
            memory_envelopes,
            keyframes,
            cached_bytes,
            max_cache_bytes,
            lru_clock,
            hits: 0,
            misses: 0,
        })
    }

    /// Restores an exact cached keyframe, pre-checks counters, swaps observer, and commits.
    fn commit_exact_hit(
        &mut self,
        turn_seq: u32,
        dynamic_state: WorldDynamicState,
    ) -> Result<(), MatchProtocolError> {
        let target_world = WorldState::from_checkpoint(self.scenario.clone(), dynamic_state)
            .map_err(|_| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::EngineError,
                    "cached replay keyframe failed restoration",
                )
            })?;
        let next_clock = checked_lru_clock(self.lru_clock, 1)?;
        let next_hits = self.hits.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "replay cache hit counter overflowed u64",
            )
        })?;
        self.observer
            .load_replay_snapshot(target_world)
            .map_err(map_replay_snapshot_error)?;
        self.lru_clock = next_clock;
        if let Some(entry) = self.keyframes.get_mut(&turn_seq) {
            entry.last_used = next_clock;
        }
        self.hits = next_hits;
        self.current_turn_seq = turn_seq;
        Ok(())
    }

    /// Reconstructs `turn_seq` on a cache miss via highest cached keyframe or Turn-0 genesis.
    fn reconstruct_target_on_miss(
        &self,
        turn_seq: u32,
    ) -> Result<ReplayMissOutcome, MatchProtocolError> {
        let cached_base = self
            .keyframes
            .range(..=turn_seq)
            .next_back()
            .map(|(&key_turn, entry)| (key_turn, entry.dynamic_state.clone()));
        let (base_turn_seq, touched_base_key, mut replay_engine) = match cached_base {
            Some((key_turn, dynamic_state)) => {
                let base_world = WorldState::from_checkpoint(self.scenario.clone(), dynamic_state)
                    .map_err(|_| {
                        MatchProtocolError::new(
                            MatchProtocolErrorCode::EngineError,
                            "cached base replay keyframe failed restoration",
                        )
                    })?;
                (
                    key_turn,
                    Some(key_turn),
                    TurnEngine::from_world_unmodified(base_world),
                )
            }
            None => (
                0,
                None,
                build_genesis_engine(&self.scenario, self.match_seed)?,
            ),
        };
        for record_turn in base_turn_seq..turn_seq {
            let Some(record) = self.turn_records.get(record_turn as usize) else {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidBoundary,
                    "missing committed turn record during replay",
                ));
            };
            if record.campaign_turn != replay_engine.turn()
                || record.active_side != replay_engine.active_side()
                || record.active_power != *replay_engine.active_power()
            {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidBoundary,
                    "replayed turn metadata disagrees with engine cursor",
                ));
            }
            let converted_steps: Vec<ReplayStep> =
                record.steps.iter().cloned().map(ReplayStep::from).collect();
            let outcome = replay_steps(&mut replay_engine, &converted_steps).map_err(|_| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::EngineError,
                    "action-only replay failed on committed turn record",
                )
            })?;
            if outcome.final_state_hash != record.post_state_hash {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::StateHashMismatch,
                    "replayed turn post_state_hash diverged from committed record",
                ));
            }
        }
        let target_world = replay_engine
            .world()
            .map_err(|_| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::EngineError,
                    "failed to borrow replayed target world",
                )
            })?
            .clone();
        let target_dynamic_state = target_world.to_dynamic_state();
        let target_byte_size = measure_canonical_json_bytes(&target_dynamic_state)?;
        Ok(ReplayMissOutcome {
            target_world,
            target_dynamic_state,
            target_byte_size,
            touched_base_key,
        })
    }

    /// Pre-checks clock and miss counters, swaps observer, then commits cache updates infallibly.
    fn commit_target_miss(
        &mut self,
        turn_seq: u32,
        outcome: ReplayMissOutcome,
    ) -> Result<(), MatchProtocolError> {
        let should_cache = outcome.target_byte_size <= self.max_cache_bytes;
        let needed_ticks = u64::from(outcome.touched_base_key.is_some()) + u64::from(should_cache);
        let _ = checked_lru_clock(self.lru_clock, needed_ticks)?;
        let next_misses = self.misses.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "replay cache miss counter overflowed u64",
            )
        })?;
        self.observer
            .load_replay_snapshot(outcome.target_world)
            .map_err(map_replay_snapshot_error)?;
        if let Some(base_key) = outcome.touched_base_key {
            self.lru_clock = self.lru_clock.saturating_add(1);
            if let Some(entry) = self.keyframes.get_mut(&base_key) {
                entry.last_used = self.lru_clock;
            }
        }
        self.misses = next_misses;
        if should_cache {
            self.evict_to_fit(outcome.target_byte_size);
            self.lru_clock = self.lru_clock.saturating_add(1);
            self.cached_bytes = self.cached_bytes.saturating_add(outcome.target_byte_size);
            self.keyframes.insert(
                turn_seq,
                CachedKeyframe {
                    dynamic_state: outcome.target_dynamic_state,
                    byte_size: outcome.target_byte_size,
                    last_used: self.lru_clock,
                },
            );
        }
        self.current_turn_seq = turn_seq;
        Ok(())
    }

    /// Evicts least-recently-used keyframes until `incoming_bytes` fits within `max_cache_bytes`.
    fn evict_to_fit(&mut self, incoming_bytes: u64) {
        while self
            .cached_bytes
            .checked_add(incoming_bytes)
            .is_none_or(|projected| projected > self.max_cache_bytes)
        {
            let Some((&evict_turn, _)) = self
                .keyframes
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
            else {
                return;
            };
            if let Some(removed) = self.keyframes.remove(&evict_turn) {
                self.cached_bytes = self.cached_bytes.saturating_sub(removed.byte_size);
            }
        }
    }
}
