//! Lazy per-side visibility/revision tracker ([`FowTracker`]) and read-only replay observer
//! session handle ([`ReplayObserverSession`]) (`RSK-045`, `RSK-046`, `RSK-100`, `RSK-134`).

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use sim_core::{
    CommandNodeId, HexRect, MajorPowerId, PlayableSide, RoleTopology, ScenarioBundleHash, SideId,
    WorldState, WorldStateHash, compute_world_state_hash,
};

use crate::digest::{compute_all_chunk_digests, compute_header_digest};
use crate::dto::{FowView, ObserverView, RenderSlice, TheaterFowSlice};
use crate::error::{FowError, FowErrorCode};
use crate::projection::{
    FrozenChunkBucket, build_fow_view, build_live_render_slice, build_observer_view,
    build_theater_fow_slice_from_fow_view, capture_frozen_chunk_buckets,
    validate_theater_scope_live,
};
use crate::visibility::{SideVisibility, derive_side_visibility, validate_viewing_side};

/// Cached per-side visibility mask, canonical SHA-256 digests, and monotonic revision counters.
#[derive(Debug, Clone)]
struct SideTrackerState {
    state_revision: u32,
    last_synced_epoch: Option<u64>,
    header_digest: [u8; 32],
    chunk_digests: Vec<[u8; 32]>,
    chunk_revisions: Vec<u32>,
    visibility: SideVisibility,
}

/// Cached unmasked observer canonical SHA-256 digests and monotonic revision counters.
#[derive(Debug, Clone)]
struct ObserverTrackerState {
    state_revision: u32,
    last_synced_epoch: Option<u64>,
    header_digest: [u8; 32],
    chunk_digests: Vec<[u8; 32]>,
    chunk_revisions: Vec<u32>,
}

/// Captures a frozen Stage 2 active-side snapshot (`FowView` + per-chunk entity buckets).
#[derive(Debug, Clone)]
pub(crate) struct Stage2CapturedMap {
    pub(crate) frozen_fow: FowView,
    pub(crate) frozen_buckets: Vec<FrozenChunkBucket>,
}

/// Lazy per-side Fog-of-War cache tracking SHA-256 dynamic chunk/header digests and monotonic
/// `state_revision` / `chunk_revision` counters (`RSK-045`, `RSK-046`, `RSK-100`).
#[derive(Debug)]
pub struct FowTracker {
    bundle_hash: ScenarioBundleHash,
    sides: BTreeMap<SideId, SideTrackerState>,
    observer: Option<ObserverTrackerState>,
}

/// Locks `tracker_mutex` without panicking, resetting corrupt state if a prior panic poisoned it.
pub(crate) fn lock_tracker(
    tracker_mutex: &Mutex<FowTracker>,
    bundle_hash: ScenarioBundleHash,
) -> MutexGuard<'_, FowTracker> {
    match tracker_mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            let mut guard = poisoned.into_inner();
            *guard = FowTracker::new(bundle_hash);
            guard
        }
    }
}

/// Returns `true` when either the header digest or any chunk digest differs from the cached state.
fn digests_changed(
    previous_header: &[u8; 32],
    next_header: &[u8; 32],
    previous_chunks: &[[u8; 32]],
    next_chunks: &[[u8; 32]],
) -> bool {
    if previous_header != next_header || previous_chunks.len() != next_chunks.len() {
        return true;
    }
    previous_chunks
        .iter()
        .zip(next_chunks.iter())
        .any(|(previous, next)| previous != next)
}

/// Computes updated per-chunk revisions, bumping only chunks whose digest changed.
fn merge_chunk_revisions(
    previous_digests: &[[u8; 32]],
    previous_revisions: &[u32],
    next_digests: &[[u8; 32]],
    next_state_revision: u32,
) -> Vec<u32> {
    let mut updated = Vec::with_capacity(next_digests.len());
    for (chunk_index, next_digest) in next_digests.iter().enumerate() {
        let unchanged = previous_digests
            .get(chunk_index)
            .is_some_and(|previous| previous == next_digest);
        let revision = if unchanged {
            previous_revisions
                .get(chunk_index)
                .copied()
                .unwrap_or(next_state_revision)
        } else {
            next_state_revision
        };
        updated.push(revision);
    }
    updated
}

impl FowTracker {
    /// Constructs an empty tracker bound to `bundle_hash` with zero pre-allocated side state.
    pub fn new(bundle_hash: ScenarioBundleHash) -> Self {
        Self {
            bundle_hash,
            sides: BTreeMap::new(),
            observer: None,
        }
    }

    /// Returns the number of viewing sides currently allocated in the tracker cache.
    pub fn allocated_side_count(&self) -> usize {
        self.sides.len()
    }

    /// Synchronizes `side` against `world`, updating dirty chunk/header digests and returning `side`'s
    /// current monotonic `state_revision`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ScenarioMismatch`], [`crate::FowErrorCode::UnknownSide`],
    /// [`crate::FowErrorCode::InactiveSide`], or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn sync_side(&mut self, world: &WorldState, side: &SideId) -> Result<u32, FowError> {
        let state = self.sync_side_internal(world, side, None)?;
        Ok(state.state_revision)
    }

    /// Returns the last synced `state_revision` for `side`, or `None` if `side` has not been synced.
    pub fn side_state_revision(&self, side: &SideId) -> Option<u32> {
        self.sides.get(side).map(|state| state.state_revision)
    }

    /// Synchronizes `side` against `world` and borrows its cached [`SideVisibility`] mask.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ScenarioMismatch`], [`crate::FowErrorCode::UnknownSide`],
    /// [`crate::FowErrorCode::InactiveSide`], or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn side_visibility(
        &mut self,
        world: &WorldState,
        side: &SideId,
    ) -> Result<&SideVisibility, FowError> {
        let state = self.sync_side_internal(world, side, None)?;
        Ok(&state.visibility)
    }

    /// Synchronizes `side` against `world` and projects a full-map allowlist [`FowView`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ScenarioMismatch`], [`crate::FowErrorCode::UnknownSide`],
    /// [`crate::FowErrorCode::InactiveSide`], or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn project_fow_view(
        &mut self,
        world: &WorldState,
        side: &SideId,
    ) -> Result<FowView, FowError> {
        self.project_fow_view_internal(world, side, None)
    }

    /// Synchronizes `side` against `world` and projects a dynamically AO-bounded [`TheaterFowSlice`].
    ///
    /// # Errors
    ///
    /// Enforces §2.4 #5 validation precedence, returning [`crate::FowErrorCode::ScenarioMismatch`],
    /// [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`],
    /// [`crate::FowErrorCode::UnknownPower`], [`crate::FowErrorCode::OwnershipMismatch`],
    /// [`crate::FowErrorCode::UnknownCommandNode`], [`crate::FowErrorCode::InvalidCommandNodeKind`],
    /// or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn project_theater_fow_slice(
        &mut self,
        world: &WorldState,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.project_theater_fow_slice_internal(
            world,
            side,
            major_power_id,
            theater_node_id,
            ao_margin_hexes,
            None,
        )
    }

    /// Synchronizes `side` against `world` and projects a viewport-bounded faction [`RenderSlice`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ScenarioMismatch`], [`crate::FowErrorCode::UnknownSide`],
    /// [`crate::FowErrorCode::InactiveSide`], or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn project_render_slice(
        &mut self,
        world: &WorldState,
        side: &SideId,
        viewport: HexRect,
    ) -> Result<RenderSlice, FowError> {
        self.project_render_slice_internal(world, side, viewport, None)
    }

    /// Projects an unmasked full-map [`ObserverView`] gated strictly behind `victor.is_some()`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ScenarioMismatch`], [`crate::FowErrorCode::ObserverNotAllowed`],
    /// or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn project_live_observer_view(
        &mut self,
        world: &WorldState,
    ) -> Result<ObserverView, FowError> {
        self.validate_bundle_hash(world)?;
        if world.turn_meta().victor.is_none() {
            return Err(FowError::new(
                FowErrorCode::ObserverNotAllowed,
                "live observer view is prohibited while campaign victor is None",
            ));
        }
        self.project_observer_view_internal(world, None)
    }

    /// Projects an unmasked viewport-bounded [`RenderSlice`] gated strictly behind `victor.is_some()`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ScenarioMismatch`], [`crate::FowErrorCode::ObserverNotAllowed`],
    /// or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn project_live_observer_render_slice(
        &mut self,
        world: &WorldState,
        viewport: HexRect,
    ) -> Result<RenderSlice, FowError> {
        self.validate_bundle_hash(world)?;
        if world.turn_meta().victor.is_none() {
            return Err(FowError::new(
                FowErrorCode::ObserverNotAllowed,
                "live observer render slice is prohibited while campaign victor is None",
            ));
        }
        self.project_observer_render_slice_internal(world, viewport, None)
    }

    /// Verifies `world` shares the scenario bundle hash bound to this tracker.
    fn validate_bundle_hash(&self, world: &WorldState) -> Result<(), FowError> {
        if world.static_scenario().bundle_hash() != self.bundle_hash {
            return Err(FowError::new(
                FowErrorCode::ScenarioMismatch,
                "world state scenario bundle hash does not match FowTracker",
            ));
        }
        Ok(())
    }

    /// Checks that every tracked side and observer state still has headroom below `u32::MAX`.
    pub(crate) fn check_revision_headroom(&self) -> Result<(), FowError> {
        if self
            .sides
            .values()
            .any(|state| state.state_revision == u32::MAX)
        {
            return Err(FowError::new(
                FowErrorCode::IntegerOverflow,
                "tracked side state revision reached u32::MAX ceiling",
            ));
        }
        if self
            .observer
            .as_ref()
            .is_some_and(|state| state.state_revision == u32::MAX)
        {
            return Err(FowError::new(
                FowErrorCode::IntegerOverflow,
                "tracked observer state revision reached u32::MAX ceiling",
            ));
        }
        Ok(())
    }

    /// Synchronizes `side` with optional `world_epoch` skip-sync gating for owning sessions.
    fn sync_side_internal(
        &mut self,
        world: &WorldState,
        side: &SideId,
        world_epoch: Option<u64>,
    ) -> Result<&SideTrackerState, FowError> {
        self.validate_bundle_hash(world)?;
        validate_viewing_side(world, side)?;

        let already_synced = world_epoch.is_some()
            && self
                .sides
                .get(side)
                .is_some_and(|state| state.last_synced_epoch == world_epoch);
        if already_synced {
            return self.sides.get(side).ok_or_else(|| {
                FowError::new(
                    FowErrorCode::SimCoreError,
                    "cached side tracker state unexpectedly absent",
                )
            });
        }

        let visibility = derive_side_visibility(world, side)?;
        let header_digest = compute_header_digest(world, Some(side));
        let chunk_digests = compute_all_chunk_digests(world, Some(&visibility));

        if let Some(existing) = self.sides.get_mut(side) {
            if digests_changed(
                &existing.header_digest,
                &header_digest,
                &existing.chunk_digests,
                &chunk_digests,
            ) {
                let next_revision = existing.state_revision.checked_add(1).ok_or_else(|| {
                    FowError::new(
                        FowErrorCode::IntegerOverflow,
                        "side state revision overflowed u32::MAX",
                    )
                })?;
                let next_chunk_revisions = merge_chunk_revisions(
                    &existing.chunk_digests,
                    &existing.chunk_revisions,
                    &chunk_digests,
                    next_revision,
                );
                existing.state_revision = next_revision;
                existing.header_digest = header_digest;
                existing.chunk_digests = chunk_digests;
                existing.chunk_revisions = next_chunk_revisions;
            }
            existing.visibility = visibility;
            existing.last_synced_epoch = world_epoch;
        } else {
            let chunk_revisions = vec![1_u32; chunk_digests.len()];
            self.sides.insert(
                side.clone(),
                SideTrackerState {
                    state_revision: 1,
                    last_synced_epoch: world_epoch,
                    header_digest,
                    chunk_digests,
                    chunk_revisions,
                    visibility,
                },
            );
        }

        self.sides.get(side).ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "inserted side tracker state unexpectedly absent",
            )
        })
    }

    /// Synchronizes observer digests with optional `world_epoch` skip-sync gating.
    fn sync_observer_internal(
        &mut self,
        world: &WorldState,
        world_epoch: Option<u64>,
    ) -> Result<&ObserverTrackerState, FowError> {
        self.validate_bundle_hash(world)?;

        let already_synced = world_epoch.is_some()
            && self
                .observer
                .as_ref()
                .is_some_and(|state| state.last_synced_epoch == world_epoch);
        if already_synced {
            return self.observer.as_ref().ok_or_else(|| {
                FowError::new(
                    FowErrorCode::SimCoreError,
                    "cached observer tracker state unexpectedly absent",
                )
            });
        }

        let header_digest = compute_header_digest(world, None);
        let chunk_digests = compute_all_chunk_digests(world, None);

        if let Some(existing) = self.observer.as_mut() {
            if digests_changed(
                &existing.header_digest,
                &header_digest,
                &existing.chunk_digests,
                &chunk_digests,
            ) {
                let next_revision = existing.state_revision.checked_add(1).ok_or_else(|| {
                    FowError::new(
                        FowErrorCode::IntegerOverflow,
                        "observer state revision overflowed u32::MAX",
                    )
                })?;
                let next_chunk_revisions = merge_chunk_revisions(
                    &existing.chunk_digests,
                    &existing.chunk_revisions,
                    &chunk_digests,
                    next_revision,
                );
                existing.state_revision = next_revision;
                existing.header_digest = header_digest;
                existing.chunk_digests = chunk_digests;
                existing.chunk_revisions = next_chunk_revisions;
            }
            existing.last_synced_epoch = world_epoch;
        } else {
            let chunk_revisions = vec![1_u32; chunk_digests.len()];
            self.observer = Some(ObserverTrackerState {
                state_revision: 1,
                last_synced_epoch: world_epoch,
                header_digest,
                chunk_digests,
                chunk_revisions,
            });
        }

        self.observer.as_ref().ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "inserted observer tracker state unexpectedly absent",
            )
        })
    }

    /// Synchronizes `side` at `world_epoch` (when `Some`) and projects [`FowView`].
    fn project_fow_view_internal(
        &mut self,
        world: &WorldState,
        side: &SideId,
        world_epoch: Option<u64>,
    ) -> Result<FowView, FowError> {
        let state = self.sync_side_internal(world, side, world_epoch)?;
        build_fow_view(world, &state.visibility, state.state_revision)
    }

    /// Synchronizes `side` at `world_epoch` (when `Some`) and projects [`TheaterFowSlice`].
    fn project_theater_fow_slice_internal(
        &mut self,
        world: &WorldState,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
        world_epoch: Option<u64>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.validate_bundle_hash(world)?;
        validate_viewing_side(world, side)?;
        validate_theater_scope_live(world, side, major_power_id, theater_node_id)?;
        let fow_view = self.project_fow_view_internal(world, side, world_epoch)?;
        Ok(build_theater_fow_slice_from_fow_view(
            &fow_view,
            world.static_scenario(),
            major_power_id,
            theater_node_id,
            ao_margin_hexes,
        ))
    }

    /// Synchronizes `side` at `world_epoch` (when `Some`) and projects faction [`RenderSlice`].
    fn project_render_slice_internal(
        &mut self,
        world: &WorldState,
        side: &SideId,
        viewport: HexRect,
        world_epoch: Option<u64>,
    ) -> Result<RenderSlice, FowError> {
        let state = self.sync_side_internal(world, side, world_epoch)?;
        build_live_render_slice(
            world,
            Some(&state.visibility),
            state.state_revision,
            &state.chunk_revisions,
            viewport,
        )
    }

    /// Synchronizes observer state at `world_epoch` (when `Some`) and projects [`ObserverView`].
    fn project_observer_view_internal(
        &mut self,
        world: &WorldState,
        world_epoch: Option<u64>,
    ) -> Result<ObserverView, FowError> {
        let state = self.sync_observer_internal(world, world_epoch)?;
        build_observer_view(world, state.state_revision)
    }

    /// Synchronizes observer state at `world_epoch` (when `Some`) and projects observer [`RenderSlice`].
    fn project_observer_render_slice_internal(
        &mut self,
        world: &WorldState,
        viewport: HexRect,
        world_epoch: Option<u64>,
    ) -> Result<RenderSlice, FowError> {
        let state = self.sync_observer_internal(world, world_epoch)?;
        build_live_render_slice(
            world,
            None,
            state.state_revision,
            &state.chunk_revisions,
            viewport,
        )
    }

    /// Epoch-gated faction [`FowView`] projection used by owning sessions.
    pub(crate) fn project_fow_view_at_epoch(
        &mut self,
        world: &WorldState,
        side: &SideId,
        world_epoch: u64,
    ) -> Result<FowView, FowError> {
        self.project_fow_view_internal(world, side, Some(world_epoch))
    }

    /// Epoch-gated faction [`TheaterFowSlice`] projection used by owning sessions.
    pub(crate) fn project_theater_fow_slice_at_epoch(
        &mut self,
        world: &WorldState,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
        world_epoch: u64,
    ) -> Result<TheaterFowSlice, FowError> {
        self.project_theater_fow_slice_internal(
            world,
            side,
            major_power_id,
            theater_node_id,
            ao_margin_hexes,
            Some(world_epoch),
        )
    }

    /// Epoch-gated faction [`RenderSlice`] projection (`O(viewport_chunks)` when already synced).
    pub(crate) fn project_render_slice_at_epoch(
        &mut self,
        world: &WorldState,
        side: &SideId,
        viewport: HexRect,
        world_epoch: u64,
    ) -> Result<RenderSlice, FowError> {
        self.project_render_slice_internal(world, side, viewport, Some(world_epoch))
    }

    /// Epoch-gated unmasked [`ObserverView`] projection (caller enforces live vs. replay gating).
    pub(crate) fn project_observer_view_at_epoch(
        &mut self,
        world: &WorldState,
        world_epoch: u64,
    ) -> Result<ObserverView, FowError> {
        self.project_observer_view_internal(world, Some(world_epoch))
    }

    /// Epoch-gated unmasked [`RenderSlice`] projection (caller enforces live vs. replay gating).
    pub(crate) fn project_observer_render_slice_at_epoch(
        &mut self,
        world: &WorldState,
        viewport: HexRect,
        world_epoch: u64,
    ) -> Result<RenderSlice, FowError> {
        self.project_observer_render_slice_internal(world, viewport, Some(world_epoch))
    }

    /// Synchronizes `side` at `world_epoch` and captures immutable Stage 2 frozen map state.
    pub(crate) fn capture_stage2_map_at_epoch(
        &mut self,
        world: &WorldState,
        side: &SideId,
        world_epoch: u64,
    ) -> Result<Stage2CapturedMap, FowError> {
        let state = self.sync_side_internal(world, side, Some(world_epoch))?;
        let frozen_fow = build_fow_view(world, &state.visibility, state.state_revision)?;
        let frozen_buckets =
            capture_frozen_chunk_buckets(world, &state.visibility, &state.chunk_revisions)?;
        Ok(Stage2CapturedMap {
            frozen_fow,
            frozen_buckets,
        })
    }

    /// Seeds a side's `state_revision` for white-box overflow testing.
    #[cfg(test)]
    pub(crate) fn seed_side_revision_for_test(
        &mut self,
        world: &WorldState,
        side: &SideId,
        revision: u32,
    ) -> Result<(), FowError> {
        let _ = self.sync_side_internal(world, side, None)?;
        if let Some(state) = self.sides.get_mut(side) {
            state.state_revision = revision;
        }
        Ok(())
    }

    /// Seeds the observer's `state_revision` for white-box overflow testing.
    #[cfg(test)]
    pub(crate) fn seed_observer_revision_for_test(
        &mut self,
        world: &WorldState,
        revision: u32,
    ) -> Result<(), FowError> {
        let _ = self.sync_observer_internal(world, None)?;
        if let Some(state) = self.observer.as_mut() {
            state.state_revision = revision;
        }
        Ok(())
    }
}

/// Read-only replay observer session exposing unmasked observer and per-side projections across
/// pre-terminal snapshots without any `WorldState` mutation APIs (`RSK-134`).
#[derive(Debug)]
pub struct ReplayObserverSession {
    world: WorldState,
    world_epoch: u64,
    tracker: Mutex<FowTracker>,
}

impl ReplayObserverSession {
    /// Creates a read-only replay observer handle bound to an immutable replay `world` snapshot.
    pub fn from_replay_snapshot(world: WorldState) -> Self {
        let bundle_hash = world.static_scenario().bundle_hash();
        Self {
            world,
            world_epoch: 0,
            tracker: Mutex::new(FowTracker::new(bundle_hash)),
        }
    }

    /// Replaces the inspected replay snapshot while enforcing pre-swap overflow checks and
    /// preserving monotonic revisions (`§2.4 #6`, `§2.4 #9`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ScenarioMismatch`] or [`crate::FowErrorCode::IntegerOverflow`]
    /// without mutating the currently loaded snapshot.
    pub fn load_replay_snapshot(&mut self, world: WorldState) -> Result<(), FowError> {
        if world.static_scenario().bundle_hash() != self.world.static_scenario().bundle_hash() {
            return Err(FowError::new(
                FowErrorCode::ScenarioMismatch,
                "replay snapshot scenario bundle hash does not match session",
            ));
        }
        let next_epoch = self.world_epoch.checked_add(1).ok_or_else(|| {
            FowError::new(
                FowErrorCode::IntegerOverflow,
                "replay session world_epoch reached u64::MAX ceiling",
            )
        })?;
        {
            let tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
            tracker.check_revision_headroom()?;
        }
        self.world = world;
        self.world_epoch = next_epoch;
        Ok(())
    }

    /// Returns the loaded snapshot's 1-based campaign turn number.
    pub fn turn(&self) -> u32 {
        self.world.turn_meta().turn
    }

    /// Returns the loaded snapshot's currently active playable side.
    pub fn active_side(&self) -> PlayableSide {
        self.world.turn_meta().active_side
    }

    /// Returns the loaded snapshot's currently active major power.
    pub fn active_power(&self) -> &MajorPowerId {
        &self.world.turn_meta().active_power
    }

    /// Returns the loaded snapshot's permanent victor, if any.
    pub fn victor(&self) -> Option<PlayableSide> {
        self.world.turn_meta().victor
    }

    /// Computes the canonical [`WorldStateHash`] of the loaded replay snapshot.
    pub fn state_hash(&self) -> WorldStateHash {
        compute_world_state_hash(&self.world)
    }

    /// Returns the derived coordinate-free [`RoleTopology`] of the loaded replay snapshot.
    pub fn role_topology(&self) -> &RoleTopology {
        self.world.role_topology()
    }

    /// Projects an unmasked full-map [`ObserverView`] for the loaded replay snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::IntegerOverflow`] if observer revisions reach `u32::MAX`.
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_observer_view_at_epoch(&self.world, self.world_epoch)
    }

    /// Projects an unmasked viewport-bounded [`RenderSlice`] for the loaded replay snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::IntegerOverflow`] if observer revisions reach `u32::MAX`.
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_observer_render_slice_at_epoch(&self.world, viewport, self.world_epoch)
    }

    /// Projects a faction-scoped [`FowView`] for `side` on the loaded replay snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::IntegerOverflow`].
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_fow_view_at_epoch(&self.world, side, self.world_epoch)
    }

    /// Projects a faction-scoped viewport-bounded [`RenderSlice`] for `side` on the loaded snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::IntegerOverflow`].
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_render_slice_at_epoch(&self.world, side, viewport, self.world_epoch)
    }

    /// Seeds `world_epoch` for white-box overflow testing.
    #[cfg(test)]
    pub(crate) fn seed_world_epoch_for_test(&mut self, epoch: u64) {
        self.world_epoch = epoch;
    }

    /// Seeds a tracked faction side's `state_revision` for white-box overflow testing.
    #[cfg(test)]
    pub(crate) fn seed_side_revision_for_test(
        &mut self,
        side: &SideId,
        revision: u32,
    ) -> Result<(), FowError> {
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.seed_side_revision_for_test(&self.world, side, revision)
    }

    /// Seeds the tracked observer's `state_revision` for white-box overflow testing.
    #[cfg(test)]
    pub(crate) fn seed_observer_revision_for_test(
        &mut self,
        revision: u32,
    ) -> Result<(), FowError> {
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.seed_observer_revision_for_test(&self.world, revision)
    }
}
