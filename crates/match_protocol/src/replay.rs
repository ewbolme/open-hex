//! Strictly read-only keyframed [`ReplaySession`] owning one unified `max_cache_bytes`-bounded
//! LRU keyframe cache and acting as the sole architectural minter of
//! [`fog_of_war::ReplayObserverSession`] (`G-6`, `INV-1`, `INV-2`, `RSK-083`, `RSK-134`).

use std::collections::BTreeMap;
use std::sync::Arc;

use fog_of_war::{
    FowError, FowView, ObserverView, RenderSlice, ReplayObserverSession, SimulationEngine,
};
use sim_core::{
    HexRect, MajorPowerId, MemoryBankKind, MemoryEnvelope, PlayableSide, RoleTopology, SideId,
    StaticScenario, WorldDynamicState, WorldState, WorldStateHash,
};
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

use crate::codec::decode_save_container;
use crate::error::{MatchProtocolError, MatchProtocolErrorCode, map_replay_snapshot_error};
use crate::hash_chain::measure_canonical_json_bytes;
use crate::session::MatchSession;
use crate::wire::{CommittedTurnRecord, ReplayCacheStats, RetainedCheckpoint, StaffDispatchRecord};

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
    if let Some(genesis_cp) = checkpoints.iter().find(|cp| cp.turn_seq == 0) {
        priority_order.push(genesis_cp);
    }
    if latest_turn_seq != 0
        && let Some(latest_cp) = checkpoints.iter().find(|cp| cp.turn_seq == latest_turn_seq)
    {
        priority_order.push(latest_cp);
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

    // Assign ascending monotonic recency in reverse priority order:
    // lowest interior < ... < highest interior < 0 < latest.
    let mut keyframes = BTreeMap::new();
    let mut lru_clock = 0u64;
    for (checkpoint, byte_size) in admitted_interiors
        .into_iter()
        .rev()
        .chain(admitted_zero)
        .chain(admitted_latest)
    {
        lru_clock = lru_clock.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "replay LRU clock overflowed u64",
            )
        })?;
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
    /// [`ReplaySession`] at `current_turn_seq == 0`.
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

    /// Opens a read-only [`ReplaySession`] at `current_turn_seq == 0` from a sealed victorious
    /// [`MatchSession`].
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
            None => {
                let genesis_engine = build_genesis_engine(&scenario, match_seed)?;
                genesis_engine
                    .world()
                    .map_err(|_| {
                        MatchProtocolError::new(
                            MatchProtocolErrorCode::EngineError,
                            "failed to borrow regenerated Turn-0 replay world",
                        )
                    })?
                    .clone()
            }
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

    /// Moves the replay cursor to `turn_seq` using cached keyframes or deterministic action-only
    /// `turn_engine::replay_steps`, updating unified LRU stats only on atomic commit.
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

        // Exact cache hit path: restore, swap observer, then commit recency & stats.
        if let Some(exact_entry) = self.keyframes.get(&turn_seq) {
            let target_world = WorldState::from_checkpoint(
                self.scenario.clone(),
                exact_entry.dynamic_state.clone(),
            )
            .map_err(|_| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::EngineError,
                    "cached replay keyframe failed restoration",
                )
            })?;
            self.observer
                .load_replay_snapshot(target_world)
                .map_err(map_replay_snapshot_error)?;
            self.touch_entry_recency(turn_seq)?;
            self.hits = self.hits.saturating_add(1);
            self.current_turn_seq = turn_seq;
            return Ok(());
        }

        // Miss path: find highest cached keyframe <= turn_seq, else regenerate Turn 0.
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

        // Swap observer before touching cache/stats/cursor so errors leave zero mutation.
        self.observer
            .load_replay_snapshot(target_world)
            .map_err(map_replay_snapshot_error)?;

        // Final infallible commit.
        if let Some(base_key) = touched_base_key {
            self.touch_entry_recency(base_key)?;
        }
        self.misses = self.misses.saturating_add(1);
        self.insert_target_keyframe(turn_seq, target_dynamic_state, target_byte_size)?;
        self.current_turn_seq = turn_seq;
        Ok(())
    }

    /// Advances the replay cursor by one power turn (`current_turn_seq + 1`).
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

    /// Projects an unmasked full-map [`ObserverView`] at `current_turn_seq`.
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.observer.observer_view()
    }

    /// Projects an unmasked viewport-bounded [`RenderSlice`] at `current_turn_seq`.
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.observer.observer_render_slice(viewport)
    }

    /// Projects a faction-scoped [`FowView`] for `side` at `current_turn_seq`.
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.observer.fow_view(side)
    }

    /// Projects a faction-scoped viewport-bounded [`RenderSlice`] for `side` at `current_turn_seq`.
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.observer.render_slice(side, viewport)
    }

    /// Advances the monotonic LRU clock and stamps `turn_seq` if cached.
    fn touch_entry_recency(&mut self, turn_seq: u32) -> Result<(), MatchProtocolError> {
        let next_clock = self.lru_clock.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "replay LRU clock overflowed u64",
            )
        })?;
        self.lru_clock = next_clock;
        if let Some(entry) = self.keyframes.get_mut(&turn_seq) {
            entry.last_used = next_clock;
        }
        Ok(())
    }

    /// Inserts target `turn_seq` into the unified LRU cache, skipping admission without eviction
    /// if `byte_size` alone exceeds `max_cache_bytes`.
    fn insert_target_keyframe(
        &mut self,
        turn_seq: u32,
        dynamic_state: WorldDynamicState,
        byte_size: u64,
    ) -> Result<(), MatchProtocolError> {
        if byte_size > self.max_cache_bytes {
            return Ok(());
        }
        while self
            .cached_bytes
            .checked_add(byte_size)
            .is_none_or(|projected| projected > self.max_cache_bytes)
        {
            let Some((&evict_turn, _)) = self
                .keyframes
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
            else {
                return Ok(());
            };
            if let Some(removed) = self.keyframes.remove(&evict_turn) {
                self.cached_bytes = self.cached_bytes.saturating_sub(removed.byte_size);
            }
        }
        let next_clock = self.lru_clock.checked_add(1).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "replay LRU clock overflowed u64",
            )
        })?;
        self.lru_clock = next_clock;
        self.cached_bytes = self.cached_bytes.saturating_add(byte_size);
        self.keyframes.insert(
            turn_seq,
            CachedKeyframe {
                dynamic_state,
                byte_size,
                last_used: next_clock,
            },
        );
        Ok(())
    }
}
