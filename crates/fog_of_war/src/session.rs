//! World-owning Fog-of-War session coordinator ([`FowSession`]) and unified [`SimulationEngine`]
//! trait (`CINV-2`, `CINV-4`, `CINV-8`, `RSK-068`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

use sim_core::{
    CommandNodeId, CommandNodeKind, DomainEvent, HexId, HexRect, MajorPowerId, PlayableSide,
    RoleTopology, SideDef, SideId, StaticScenario, TurnAction, WorldState, WorldStateHash,
    compute_world_state_hash,
};

use crate::dto::{
    CombatReport, CombatReportLog, FilteredDomainEvent, FowHexView, FowView, ObserverView,
    RawCombatReport, RenderSlice, Stage2ValidationView, TheaterFowSlice, TurnEventLog,
};
use crate::error::{
    ApplyActionError, FowError, FowErrorCode, ValidationError, ValidationErrorCode,
};
use crate::events::{SideLogBuffer, ingest_events_and_combat_reports};
use crate::projection::{
    FrozenChunkBucket, SpottedEntitySnapshot, build_diplomacy_view, build_economy_view,
    build_friendly_entities, build_frozen_stage2_render_slice,
    build_theater_fow_slice_from_fow_view, project_fow_hex, validate_theater_scope,
};
use crate::tracker::{FowTracker, lock_tracker};
use crate::validation::{
    DomainActionValidator, TurnExecutionStage, ValidationView, validate_stage2_action,
    validate_with_guards,
};
use crate::visibility::{
    HexVisibility, SideVisibility, apply_recon_sweep, apply_recon_sweep_radius,
    clear_side_transient_reveals, compute_max_sensor_range, derive_side_visibility,
    is_last_active_power_on_side, is_nation_active_on_side, playable_side_id,
    validate_viewing_side,
};

/// Pre-mutation side attribution attached to a [`DomainEvent`] for eager emission-time filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventAttribution {
    /// Side owning a captured facility prior to reconciliation (`FacilityReconciled`).
    pub former_facility_owner_side: Option<SideId>,
    /// Side owning the moving entity (`SurpriseEncounter`, `ZocContact`, `NonCombatSeaContact`).
    pub moving_entity_side: Option<SideId>,
    /// Side owning the contacted entity (`SurpriseEncounter`).
    pub contacted_entity_side: Option<SideId>,
}

/// Ground-truth [`DomainEvent`] paired with pre-mutation [`EventAttribution`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotatedDomainEvent {
    /// Authoritative simulation domain event.
    pub event: DomainEvent,
    /// Pre-mutation side attribution used during eager per-side filtering.
    pub attribution: EventAttribution,
}

/// Active-side filtered outputs returned by `FowSession::execute_action` and
/// `SimulationEngine::apply_action`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyActionResult {
    /// Events emitted by this action, filtered strictly for `active_side_id`.
    pub events: Vec<FilteredDomainEvent>,
    /// Combat reports emitted by this action, filtered strictly for `active_side_id`.
    pub combat_reports: Vec<CombatReport>,
    /// `true` iff live Stage 3 execution expanded visibility, spotted entities, or active-side outputs.
    pub visibility_expanded: bool,
}

/// Turn completion summary and snapshots returned by `FowSession::complete_turn` and
/// `SimulationEngine::end_turn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndTurnResult {
    /// 1-based turn number of the completed turn.
    pub completed_turn: u32,
    /// Major power whose turn just completed.
    pub completed_power: MajorPowerId,
    /// Playable faction side identifier of `completed_power`.
    pub completed_side_id: SideId,
    /// `true` iff post-`advance_turn` `is_last_active_power_on_side` ran end-of-side-half clearing.
    pub transient_reveals_cleared: bool,
    /// Snapshot of `completed_side_id`'s filtered turn event log (stamped with `completed_turn`).
    pub turn_event_log: TurnEventLog,
    /// Snapshot of `completed_side_id`'s filtered combat report log (stamped with `completed_turn`).
    pub combat_reports: CombatReportLog,
    /// Next 1-based campaign turn number.
    pub next_turn: u32,
    /// Next active playable side.
    pub next_active_side: PlayableSide,
    /// Next active major power identifier.
    pub next_active_power: MajorPowerId,
}

/// Immutable turn-start map freeze and mutable Stage 2 composite validation view held during
/// [`TurnExecutionStage::Stage2Strategic`].
#[derive(Debug)]
struct Stage2FrozenState {
    frozen_fow: FowView,
    frozen_buckets: Vec<FrozenChunkBucket>,
    frozen_command_node_meta: BTreeMap<CommandNodeId, (MajorPowerId, CommandNodeKind)>,
    ever_own_active_hexes: BTreeSet<HexId>,
    validation_view: Stage2ValidationView,
}

/// Resolves the scenario's declared [`SideId`] for playable `target` without panicking.
fn resolve_playable_side_id(world: &WorldState, target: PlayableSide) -> SideId {
    if let Some(side_id) = playable_side_id(world, target) {
        return side_id.clone();
    }
    let fallback_slug = match target {
        PlayableSide::Allies => "allies",
        PlayableSide::Axis => "axis",
    };
    match SideId::new(fallback_slug) {
        Ok(side_id) => side_id,
        Err(_) => std::process::abort(),
    }
}

/// Collects all hexes currently owned by an active nation on `side`.
fn collect_own_active_hexes(world: &WorldState, side: &SideId) -> BTreeSet<HexId> {
    let scenario = world.static_scenario();
    let mut owned_hexes = BTreeSet::new();
    for (hex_index, dynamic_hex) in world.hexes().iter().enumerate() {
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let Ok(owner_nation) = scenario.nation_for_slot(owner_slot) else {
            continue;
        };
        if is_nation_active_on_side(world, owner_nation, side)
            && let Ok(hex_id_u32) = u32::try_from(hex_index)
        {
            owned_hexes.insert(HexId(hex_id_u32));
        }
    }
    owned_hexes
}

/// Projects a hex that left own-active ownership during Stage 2, returning `None` when it must be
/// elided (`owner.is_none() && Unseen`).
fn project_exited_own_active_hex(
    world: &WorldState,
    active_side: &SideId,
    frozen_fow: &FowView,
    hex_id: HexId,
) -> Result<Option<FowHexView>, FowError> {
    let frozen_visibility = frozen_fow.hex_visibility(hex_id);
    let live_owner = world
        .hex_dynamic(hex_id)
        .ok()
        .and_then(|dynamic_hex| dynamic_hex.owner)
        .and_then(|slot| world.static_scenario().nation_for_slot(slot).ok())
        .cloned();

    if frozen_visibility == HexVisibility::Unseen {
        if live_owner.is_none() {
            return Ok(None);
        }
        return project_fow_hex(world, hex_id, HexVisibility::Unseen, Some(active_side)).map(Some);
    }

    if let Some(existing_frozen) = frozen_fow.hex_view(hex_id) {
        let mut updated_hex = existing_frozen.clone();
        updated_hex.owner = live_owner;
        updated_hex.supply_level = None;
        return Ok(Some(updated_hex));
    }

    project_fow_hex(world, hex_id, frozen_visibility, Some(active_side)).map(Some)
}

/// Refreshes [`Stage2ValidationView`] after a committed Stage 2 strategic action while keeping
/// visibility and spotted entities strictly frozen to `stage2.frozen_fow` (`§2.4 #8`).
fn refresh_stage2_validation_view(
    world: &WorldState,
    active_side: &SideId,
    stage2: &mut Stage2FrozenState,
) -> Result<(), FowError> {
    let current_own_active = collect_own_active_hexes(world, active_side);
    for &hex_id in &current_own_active {
        stage2.ever_own_active_hexes.insert(hex_id);
    }

    let friendly = build_friendly_entities(world, active_side)?;
    let diplomacy = build_diplomacy_view(world, Some(active_side))?;
    let economy = build_economy_view(world, Some(active_side))?;

    let mut hex_map: BTreeMap<HexId, FowHexView> = stage2
        .frozen_fow
        .hexes
        .iter()
        .cloned()
        .map(|entry| (entry.hex_id, entry))
        .collect();

    // Case 1: ALL currently own-active hexes sync owner + own-active dynamic fields with frozen visibility.
    for &hex_id in &current_own_active {
        let frozen_visibility = stage2.frozen_fow.hex_visibility(hex_id);
        let refreshed_hex = project_fow_hex(world, hex_id, frozen_visibility, Some(active_side))?;
        hex_map.insert(hex_id, refreshed_hex);
    }

    // Case 2: ALL hexes that left own-active ownership sync owner, clear `supply_level`, redact
    // dynamic fields when `Unseen`, and elide if `owner.is_none() && Unseen`.
    for &hex_id in &stage2.ever_own_active_hexes {
        if current_own_active.contains(&hex_id) {
            continue;
        }
        match project_exited_own_active_hex(world, active_side, &stage2.frozen_fow, hex_id)? {
            Some(updated_hex) => {
                hex_map.insert(hex_id, updated_hex);
            }
            None => {
                hex_map.remove(&hex_id);
            }
        }
    }

    let composite_view = stage2.validation_view.as_fow_view_mut();
    composite_view.victor = world.turn_meta().victor;
    composite_view.diplomacy = diplomacy;
    composite_view.economy = economy;
    composite_view.friendly_command_nodes = friendly.command_nodes;
    composite_view.friendly_ground_units = friendly.ground_units;
    composite_view.friendly_port_ships = friendly.port_ships;
    composite_view.friendly_task_forces = friendly.task_forces;
    composite_view.friendly_air_wings = friendly.air_wings;
    composite_view.friendly_fixed_attachments = friendly.fixed_attachments;
    composite_view.hexes = hex_map.into_values().collect();
    Ok(())
}

/// Reusable world-owning Fog-of-War session coordinator managing Stage 2 map freezing, lazy
/// per-side revision tracking, eager per-side bounded event/combat buffers, and guarded mutators.
#[derive(Debug)]
pub struct FowSession {
    world: WorldState,
    world_epoch: u64,
    max_sensor_range: u8,
    allies_side_id: SideId,
    axis_side_id: SideId,
    tracker: Mutex<FowTracker>,
    stage: TurnExecutionStage,
    stage2: Option<Stage2FrozenState>,
    active_fow_view_cache: OnceLock<FowView>,
    active_visibility_cache: OnceLock<SideVisibility>,
    side_logs: BTreeMap<SideId, SideLogBuffer>,
}

impl FowSession {
    /// Creates a new [`FowSession`] owning `world` at `TurnExecutionStage::TurnStart` and
    /// `world_epoch == 0`.
    pub fn new(world: WorldState) -> Self {
        let bundle_hash = world.static_scenario().bundle_hash();
        let max_sensor_range = compute_max_sensor_range(world.static_scenario());
        let allies_side_id = resolve_playable_side_id(&world, PlayableSide::Allies);
        let axis_side_id = resolve_playable_side_id(&world, PlayableSide::Axis);
        Self {
            world,
            world_epoch: 0,
            max_sensor_range,
            allies_side_id,
            axis_side_id,
            tracker: Mutex::new(FowTracker::new(bundle_hash)),
            stage: TurnExecutionStage::TurnStart,
            stage2: None,
            active_fow_view_cache: OnceLock::new(),
            active_visibility_cache: OnceLock::new(),
            side_logs: BTreeMap::new(),
        }
    }

    /// Borrows the authoritative owned [`WorldState`] read-only.
    pub fn world(&self) -> &WorldState {
        &self.world
    }

    /// Returns the shared immutable [`StaticScenario`].
    pub fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.world.static_scenario()
    }

    /// Returns the coordinate-free derived [`RoleTopology`].
    pub fn role_topology(&self) -> &RoleTopology {
        self.world.role_topology()
    }

    /// Returns the current 1-based campaign turn number.
    pub fn turn(&self) -> u32 {
        self.world.turn_meta().turn
    }

    /// Returns the currently active playable side.
    pub fn active_side(&self) -> PlayableSide {
        self.world.turn_meta().active_side
    }

    /// Returns the [`SideId`] of the currently active playable side.
    pub fn active_side_id(&self) -> &SideId {
        match self.world.turn_meta().active_side {
            PlayableSide::Allies => &self.allies_side_id,
            PlayableSide::Axis => &self.axis_side_id,
        }
    }

    /// Returns the currently active major power identifier.
    pub fn active_power(&self) -> &MajorPowerId {
        &self.world.turn_meta().active_power
    }

    /// Returns the permanent campaign victor, if declared.
    pub fn victor(&self) -> Option<PlayableSide> {
        self.world.turn_meta().victor
    }

    /// Returns the current monotonic [`TurnExecutionStage`].
    pub fn stage(&self) -> TurnExecutionStage {
        self.stage
    }

    /// Computes the canonical [`WorldStateHash`] of the owned world state.
    pub fn state_hash(&self) -> WorldStateHash {
        compute_world_state_hash(&self.world)
    }

    /// Returns the monotonic mutation epoch counter (`0` initially, incremented by `1` per mutation).
    pub fn world_epoch(&self) -> u64 {
        self.world_epoch
    }

    /// Validates side existence/activity and Stage 2 non-active-side gating (§2.4 #5 steps 1–2).
    fn validate_side_query(&self, side: &SideId) -> Result<(), FowError> {
        validate_viewing_side(&self.world, side)?;
        if self.stage == TurnExecutionStage::Stage2Strategic && side != self.active_side_id() {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "non-active side queries are prohibited during Stage 2 strategic orders",
            ));
        }
        Ok(())
    }

    /// Lazily derives and caches the active side's [`SideVisibility`] mask for the current epoch.
    fn active_visibility(&self) -> Result<&SideVisibility, FowError> {
        if let Some(cached) = self.active_visibility_cache.get() {
            return Ok(cached);
        }
        let derived = derive_side_visibility(&self.world, self.active_side_id())?;
        let _ = self.active_visibility_cache.set(derived);
        self.active_visibility_cache.get().ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "failed to populate active side visibility cache",
            )
        })
    }

    /// Pre-checks `world_epoch < u64::MAX` and `state_revision < u32::MAX` across all tracked sides
    /// and observer state prior to any mutation (`§2.4 #6`).
    fn check_mutation_overflow_guards(&self) -> Result<u64, FowError> {
        let next_epoch = self.world_epoch.checked_add(1).ok_or_else(|| {
            FowError::new(
                FowErrorCode::IntegerOverflow,
                "session world_epoch reached u64::MAX ceiling",
            )
        })?;
        {
            let tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
            tracker.check_revision_headroom()?;
        }
        Ok(next_epoch)
    }

    /// Snapshots `side`'s buffered [`TurnEventLog`] stamped with `turn`, defaulting to empty.
    fn snapshot_turn_event_log_for(&self, side: &SideId, turn: u32) -> TurnEventLog {
        self.side_logs.get(side).map_or_else(
            || TurnEventLog {
                viewing_side: side.clone(),
                turn,
                truncated_count: 0,
                entries: Vec::new(),
            },
            |buffer| buffer.snapshot_turn_event_log(side, turn),
        )
    }

    /// Snapshots `side`'s buffered [`CombatReportLog`] stamped with `turn`, defaulting to empty.
    fn snapshot_combat_report_log_for(&self, side: &SideId, turn: u32) -> CombatReportLog {
        self.side_logs.get(side).map_or_else(
            || CombatReportLog {
                viewing_side: side.clone(),
                turn,
                truncated_count: 0,
                reports: Vec::new(),
            },
            |buffer| buffer.snapshot_combat_report_log(side, turn),
        )
    }

    /// Captures pre-mutation active visibility and spotted non-friendly entities for live actions.
    fn capture_pre_live_snapshot(
        &self,
    ) -> Result<(SideVisibility, SpottedEntitySnapshot), FowError> {
        let pre_visibility = self.active_visibility()?.clone();
        let pre_spotted = SpottedEntitySnapshot::capture(&self.world, &pre_visibility);
        Ok((pre_visibility, pre_spotted))
    }

    /// Updates Stage 2 composite state after a committed Stage 2 action, auto-exiting on victory.
    fn finalize_stage2_action(&mut self, active_side_id: &SideId) -> Result<(), FowError> {
        if self.world.turn_meta().victor.is_some() {
            self.stage2 = None;
            self.stage = TurnExecutionStage::LiveExecution;
            self.invalidate_active_caches();
            let synced_view = {
                let mut tracker =
                    lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
                tracker.project_fow_view_at_epoch(&self.world, active_side_id, self.world_epoch)?
            };
            let _ = self.active_fow_view_cache.set(synced_view);
        } else if let Some(stage2) = self.stage2.as_mut() {
            refresh_stage2_validation_view(&self.world, active_side_id, stage2)?;
        }
        Ok(())
    }

    /// Advances stage to `LiveExecution`, caches post-action visibility, and computes
    /// `visibility_expanded`.
    fn finalize_live_action(
        &mut self,
        active_side_id: &SideId,
        pre_live_snapshot: Option<(SideVisibility, SpottedEntitySnapshot)>,
        has_active_outputs: bool,
    ) -> Result<bool, FowError> {
        self.stage = TurnExecutionStage::LiveExecution;
        let post_visibility = derive_side_visibility(&self.world, active_side_id)?;
        let post_spotted = SpottedEntitySnapshot::capture(&self.world, &post_visibility);
        let visibility_expanded = if let Some((pre_visibility, pre_spotted)) = pre_live_snapshot {
            post_visibility.has_new_visible_hex_over(&pre_visibility)
                || post_spotted.has_new_spotted_over(&pre_spotted)
                || has_active_outputs
        } else {
            has_active_outputs
        };
        let _ = self.active_visibility_cache.set(post_visibility);
        Ok(visibility_expanded)
    }

    /// Prunes vacated or inactive neutral log buffers and clears active neutral buffers on round
    /// rollover (`next_turn > completed_turn`).
    fn prune_and_rollover_side_logs(&mut self, completed_turn: u32, next_turn: u32) {
        let inactive_sides: Vec<SideId> = self
            .side_logs
            .keys()
            .filter(|side_id| validate_viewing_side(&self.world, side_id).is_err())
            .cloned()
            .collect();
        for side_id in inactive_sides {
            self.side_logs.remove(&side_id);
        }
        if next_turn > completed_turn {
            for (side_id, buffer) in &mut self.side_logs {
                if matches!(
                    self.world.static_scenario().sides().get(side_id),
                    Some(SideDef::Neutral)
                ) {
                    buffer.clear();
                }
            }
        }
    }

    /// Invalidates lazy active-side view and visibility caches after world mutation.
    fn invalidate_active_caches(&mut self) {
        let _ = self.active_fow_view_cache.take();
        let _ = self.active_visibility_cache.take();
    }

    /// Returns the cached [`FowView`] for `active_side_id` (map-frozen during `Stage2Strategic`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::IntegerOverflow`] if tracker revisions reach `u32::MAX`.
    pub fn active_fow_view(&self) -> Result<&FowView, FowError> {
        if self.stage == TurnExecutionStage::Stage2Strategic {
            return self
                .stage2
                .as_ref()
                .map(|frozen| &frozen.frozen_fow)
                .ok_or_else(|| {
                    FowError::new(
                        FowErrorCode::StageViolation,
                        "Stage 2 frozen state is unexpectedly absent",
                    )
                });
        }
        if let Some(cached) = self.active_fow_view_cache.get() {
            return Ok(cached);
        }
        let projected = {
            let mut tracker =
                lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
            tracker.project_fow_view_at_epoch(
                &self.world,
                self.active_side_id(),
                self.world_epoch,
            )?
        };
        let _ = self.active_fow_view_cache.set(projected);
        self.active_fow_view_cache.get().ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "failed to populate active FowView cache",
            )
        })
    }

    /// Projects a full-map [`FowView`] for `side` (map-frozen for `active_side_id` in Stage 2;
    /// fails with `StageViolation` for non-active sides during `Stage2Strategic`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`],
    /// [`crate::FowErrorCode::StageViolation`], or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.validate_side_query(side)?;
        if self.stage == TurnExecutionStage::Stage2Strategic {
            return self
                .stage2
                .as_ref()
                .map(|frozen| frozen.frozen_fow.clone())
                .ok_or_else(|| {
                    FowError::new(
                        FowErrorCode::StageViolation,
                        "Stage 2 frozen state is unexpectedly absent",
                    )
                });
        }
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_fow_view_at_epoch(&self.world, side, self.world_epoch)
    }

    /// Projects a dynamically AO-bounded [`TheaterFowSlice`] enforcing §2.4 #5 validation precedence.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`],
    /// [`crate::FowErrorCode::StageViolation`], [`crate::FowErrorCode::UnknownPower`],
    /// [`crate::FowErrorCode::OwnershipMismatch`], [`crate::FowErrorCode::UnknownCommandNode`],
    /// [`crate::FowErrorCode::InvalidCommandNodeKind`], or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.validate_side_query(side)?;
        if self.stage == TurnExecutionStage::Stage2Strategic {
            let frozen = self.stage2.as_ref().ok_or_else(|| {
                FowError::new(
                    FowErrorCode::StageViolation,
                    "Stage 2 frozen state is unexpectedly absent",
                )
            })?;
            validate_theater_scope(
                &frozen.frozen_fow.diplomacy.major_powers,
                &frozen.frozen_command_node_meta,
                side,
                major_power_id,
                theater_node_id,
            )?;
            return Ok(build_theater_fow_slice_from_fow_view(
                &frozen.frozen_fow,
                self.world.static_scenario(),
                major_power_id,
                theater_node_id,
                ao_margin_hexes,
            ));
        }
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_theater_fow_slice_at_epoch(
            &self.world,
            side,
            major_power_id,
            theater_node_id,
            ao_margin_hexes,
            self.world_epoch,
        )
    }

    /// Projects a viewport-bounded faction [`RenderSlice`] for `side` (`O(viewport_chunks)` when
    /// synced or in Stage 2).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`],
    /// [`crate::FowErrorCode::StageViolation`], or [`crate::FowErrorCode::IntegerOverflow`].
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.validate_side_query(side)?;
        if self.stage == TurnExecutionStage::Stage2Strategic {
            let frozen = self.stage2.as_ref().ok_or_else(|| {
                FowError::new(
                    FowErrorCode::StageViolation,
                    "Stage 2 frozen state is unexpectedly absent",
                )
            })?;
            return build_frozen_stage2_render_slice(
                self.world.static_scenario(),
                &frozen.frozen_fow,
                &frozen.frozen_buckets,
                viewport,
            );
        }
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_render_slice_at_epoch(&self.world, side, viewport, self.world_epoch)
    }

    /// Returns the Stage 2 composite [`Stage2ValidationView`], valid strictly during `Stage2Strategic`.
    ///
    /// # Errors
    ///
    /// Checks [`crate::FowErrorCode::MatchEnded`] ahead of [`crate::FowErrorCode::StageViolation`].
    pub fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        if self.world.turn_meta().victor.is_some() {
            return Err(FowError::new(
                FowErrorCode::MatchEnded,
                "Stage 2 validation view is unavailable after campaign victory",
            ));
        }
        if self.stage != TurnExecutionStage::Stage2Strategic {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "Stage 2 validation view is only available during Stage 2 strategic orders",
            ));
        }
        self.stage2
            .as_ref()
            .map(|frozen| &frozen.validation_view)
            .ok_or_else(|| {
                FowError::new(
                    FowErrorCode::StageViolation,
                    "Stage 2 frozen state is unexpectedly absent",
                )
            })
    }

    /// Projects a live unmasked [`ObserverView`] strictly after `victor.is_some()`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ObserverNotAllowed`] while `victor.is_none()`, or
    /// [`crate::FowErrorCode::IntegerOverflow`].
    pub fn observer_view(&self) -> Result<ObserverView, FowError> {
        if self.world.turn_meta().victor.is_none() {
            return Err(FowError::new(
                FowErrorCode::ObserverNotAllowed,
                "live observer view is prohibited while campaign victor is None",
            ));
        }
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_observer_view_at_epoch(&self.world, self.world_epoch)
    }

    /// Projects a live unmasked viewport-bounded [`RenderSlice`] strictly after `victor.is_some()`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ObserverNotAllowed`] while `victor.is_none()`, or
    /// [`crate::FowErrorCode::IntegerOverflow`].
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        if self.world.turn_meta().victor.is_none() {
            return Err(FowError::new(
                FowErrorCode::ObserverNotAllowed,
                "live observer render slice is prohibited while campaign victor is None",
            ));
        }
        let mut tracker = lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
        tracker.project_observer_render_slice_at_epoch(&self.world, viewport, self.world_epoch)
    }

    /// Returns `side`'s eagerly filtered [`TurnEventLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::StageViolation`] (non-active side during Stage 2).
    pub fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.validate_side_query(side)?;
        Ok(self.snapshot_turn_event_log_for(side, self.world.turn_meta().turn))
    }

    /// Returns `side`'s eagerly filtered [`CombatReportLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::StageViolation`] (non-active side during Stage 2).
    pub fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.validate_side_query(side)?;
        Ok(self.snapshot_combat_report_log_for(side, self.world.turn_meta().turn))
    }

    /// Validates `action` read-only with zero `WorldState` clone or mutation (`CINV-4`).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] enforcing §2.4 #8 guard precedence and domain rules.
    pub fn validate_action(
        &self,
        validator: &dyn DomainActionValidator,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        if self.stage == TurnExecutionStage::Stage2Strategic {
            let frozen = self.stage2.as_ref().ok_or_else(|| {
                ValidationError::new(
                    ValidationErrorCode::WrongTurnPhase,
                    "Stage 2 validation state is absent",
                )
            })?;
            return validate_stage2_action(
                validator,
                &frozen.validation_view,
                self.world.static_scenario(),
                action,
            );
        }

        let visibility = self.active_visibility().map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::NotActivePower,
                "active side visibility could not be derived",
            )
        })?;
        let live_view = ValidationView::from_live(&self.world, visibility);
        validate_with_guards(
            validator,
            &live_view,
            self.world.static_scenario(),
            action,
            false,
        )
    }

    /// Enters `Stage2Strategic` from `TurnStart`, freezing active-side map visibility and chunks.
    ///
    /// # Errors
    ///
    /// Checks [`crate::FowErrorCode::MatchEnded`] ahead of [`crate::FowErrorCode::StageViolation`],
    /// and returns [`crate::FowErrorCode::IntegerOverflow`] on revision ceiling exhaustion.
    pub fn begin_stage2(&mut self) -> Result<(), FowError> {
        if self.world.turn_meta().victor.is_some() {
            return Err(FowError::new(
                FowErrorCode::MatchEnded,
                "cannot begin Stage 2 after a campaign victor is declared",
            ));
        }
        if self.stage != TurnExecutionStage::TurnStart {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "Stage 2 can only be entered from TurnStart",
            ));
        }

        let active_side_id = self.active_side_id().clone();
        let captured = {
            let mut tracker =
                lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
            tracker.capture_stage2_map_at_epoch(&self.world, &active_side_id, self.world_epoch)?
        };
        let frozen_command_node_meta: BTreeMap<CommandNodeId, (MajorPowerId, CommandNodeKind)> =
            self.world
                .entities()
                .command_nodes
                .iter()
                .map(|(node_id, node)| (node_id.clone(), (node.major_power_id.clone(), node.kind)))
                .collect();
        let ever_own_active_hexes = collect_own_active_hexes(&self.world, &active_side_id);
        let validation_view = Stage2ValidationView::new(captured.frozen_fow.clone());

        self.stage2 = Some(Stage2FrozenState {
            frozen_fow: captured.frozen_fow,
            frozen_buckets: captured.frozen_buckets,
            frozen_command_node_meta,
            ever_own_active_hexes,
            validation_view,
        });
        self.stage = TurnExecutionStage::Stage2Strategic;
        self.invalidate_active_caches();
        Ok(())
    }

    /// Exits `Stage2Strategic`, refreshes `FowTracker` once for `active_side_id`, transitions to
    /// `LiveExecution`, and returns the post-Stage-2 [`FowView`].
    ///
    /// # Errors
    ///
    /// Checks [`crate::FowErrorCode::MatchEnded`] ahead of [`crate::FowErrorCode::StageViolation`],
    /// and returns [`crate::FowErrorCode::IntegerOverflow`] on revision ceiling exhaustion.
    pub fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        if self.world.turn_meta().victor.is_some() {
            return Err(FowError::new(
                FowErrorCode::MatchEnded,
                "cannot finish Stage 2 after a campaign victor is declared",
            ));
        }
        if self.stage != TurnExecutionStage::Stage2Strategic {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "finish_stage2 requires active Stage2Strategic phase",
            ));
        }

        let active_side_id = self.active_side_id().clone();
        let refreshed_view = {
            let mut tracker =
                lock_tracker(&self.tracker, self.world.static_scenario().bundle_hash());
            tracker.project_fow_view_at_epoch(&self.world, &active_side_id, self.world_epoch)?
        };

        self.stage2 = None;
        self.stage = TurnExecutionStage::LiveExecution;
        self.invalidate_active_caches();
        let _ = self.active_fow_view_cache.set(refreshed_view.clone());
        Ok(refreshed_view)
    }

    /// Validates `action` read-only, enforces pre-mutation overflow guards, runs `mutate`, eagerly
    /// filters returned events/combat reports into per-side buffers, updates Stage 2 or live state,
    /// and returns active-side [`ApplyActionResult`].
    ///
    /// # Errors
    ///
    /// Returns [`ApplyActionError::Validation`] or [`ApplyActionError::Engine`] with zero mutation
    /// when pre-checks or `mutate` fail.
    pub fn execute_action<F>(
        &mut self,
        validator: &dyn DomainActionValidator,
        action: &TurnAction,
        mutate: F,
    ) -> Result<ApplyActionResult, ApplyActionError>
    where
        F: FnOnce(
            &mut WorldState,
        ) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError>,
    {
        self.validate_action(validator, action)
            .map_err(ApplyActionError::Validation)?;
        let next_epoch = self
            .check_mutation_overflow_guards()
            .map_err(ApplyActionError::Engine)?;

        let in_stage2 = self.stage == TurnExecutionStage::Stage2Strategic;
        let pre_live_snapshot = if in_stage2 {
            None
        } else {
            Some(
                self.capture_pre_live_snapshot()
                    .map_err(ApplyActionError::Engine)?,
            )
        };

        let (raw_events, raw_combat_reports) =
            mutate(&mut self.world).map_err(ApplyActionError::Engine)?;

        self.world_epoch = next_epoch;
        self.invalidate_active_caches();

        let active_side_id = self.active_side_id().clone();
        let frozen_active_fow = if in_stage2 {
            self.stage2
                .as_ref()
                .map(|frozen| (&active_side_id, &frozen.frozen_fow))
        } else {
            None
        };
        let (filtered_events, filtered_combat_reports) = ingest_events_and_combat_reports(
            &self.world,
            &mut self.side_logs,
            &active_side_id,
            &raw_events,
            &raw_combat_reports,
            frozen_active_fow,
            self.max_sensor_range,
        );

        let visibility_expanded = if in_stage2 {
            self.finalize_stage2_action(&active_side_id)
                .map_err(ApplyActionError::Engine)?;
            false
        } else {
            let has_active_outputs =
                !filtered_events.is_empty() || !filtered_combat_reports.is_empty();
            self.finalize_live_action(&active_side_id, pre_live_snapshot, has_active_outputs)
                .map_err(ApplyActionError::Engine)?
        };

        Ok(ApplyActionResult {
            events: filtered_events,
            combat_reports: filtered_combat_reports,
            visibility_expanded,
        })
    }

    /// Runs a guarded non-action mutation on `WorldState` outside `Stage2Strategic` and pre-victory,
    /// eagerly filtering returned events/combat reports into per-side buffers.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::MatchEnded`], [`crate::FowErrorCode::StageViolation`],
    /// [`crate::FowErrorCode::IntegerOverflow`], or any error returned by `mutate`.
    pub fn mutate_world<F, R>(&mut self, mutate: F) -> Result<R, FowError>
    where
        F: FnOnce(
            &mut WorldState,
        )
            -> Result<(R, Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError>,
    {
        if self.world.turn_meta().victor.is_some() {
            return Err(FowError::new(
                FowErrorCode::MatchEnded,
                "cannot mutate world state after a campaign victor is declared",
            ));
        }
        if self.stage == TurnExecutionStage::Stage2Strategic {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "mutate_world is prohibited during Stage 2 strategic orders",
            ));
        }
        let next_epoch = self.check_mutation_overflow_guards()?;
        let (result_value, raw_events, raw_combat_reports) = mutate(&mut self.world)?;

        self.world_epoch = next_epoch;
        self.invalidate_active_caches();
        let active_side_id = self.active_side_id().clone();
        let _ = ingest_events_and_combat_reports(
            &self.world,
            &mut self.side_logs,
            &active_side_id,
            &raw_events,
            &raw_combat_reports,
            None,
            self.max_sensor_range,
        );
        Ok(result_value)
    }

    /// Atomically applies transient recon reveals to `side` outside `Stage2Strategic`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::StageViolation`], [`crate::FowErrorCode::IntegerOverflow`],
    /// [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::OutOfBounds`].
    pub fn apply_recon_sweep(&mut self, side: &SideId, hexes: &[HexId]) -> Result<u32, FowError> {
        if self.stage == TurnExecutionStage::Stage2Strategic {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "apply_recon_sweep is prohibited during Stage 2 strategic orders",
            ));
        }
        let next_epoch = self.check_mutation_overflow_guards()?;
        let added = apply_recon_sweep(&mut self.world, side, hexes)?;
        self.world_epoch = next_epoch;
        self.invalidate_active_caches();
        Ok(added)
    }

    /// Applies map-clamped radius transient recon reveals to `side` outside `Stage2Strategic`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::StageViolation`], [`crate::FowErrorCode::IntegerOverflow`],
    /// [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::OutOfBounds`].
    pub fn apply_recon_sweep_radius(
        &mut self,
        side: &SideId,
        center: HexId,
        radius: u8,
    ) -> Result<u32, FowError> {
        if self.stage == TurnExecutionStage::Stage2Strategic {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "apply_recon_sweep_radius is prohibited during Stage 2 strategic orders",
            ));
        }
        let next_epoch = self.check_mutation_overflow_guards()?;
        let added = apply_recon_sweep_radius(&mut self.world, side, center, radius)?;
        self.world_epoch = next_epoch;
        self.invalidate_active_caches();
        Ok(added)
    }

    /// Clears transient reveals for `side` outside `Stage2Strategic`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::StageViolation`], [`crate::FowErrorCode::IntegerOverflow`],
    /// [`crate::FowErrorCode::UnknownSide`], or [`crate::FowErrorCode::InactiveSide`].
    pub fn clear_side_transient_reveals(&mut self, side: &SideId) -> Result<(), FowError> {
        if self.stage == TurnExecutionStage::Stage2Strategic {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "clear_side_transient_reveals is prohibited during Stage 2 strategic orders",
            ));
        }
        let next_epoch = self.check_mutation_overflow_guards()?;
        clear_side_transient_reveals(&mut self.world, side)?;
        self.world_epoch = next_epoch;
        self.invalidate_active_caches();
        Ok(())
    }

    /// Executes the canonical 8-step turn completion lifecycle (`§2.4 #7`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::MatchEnded`], [`crate::FowErrorCode::StageViolation`],
    /// [`crate::FowErrorCode::IntegerOverflow`], or any error returned by `advance_turn`.
    pub fn complete_turn<F>(&mut self, advance_turn: F) -> Result<EndTurnResult, FowError>
    where
        F: FnOnce(
            &mut WorldState,
        ) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError>,
    {
        // Step 1: MatchEnded -> StageViolation -> overflow pre-checks.
        if self.world.turn_meta().victor.is_some() {
            return Err(FowError::new(
                FowErrorCode::MatchEnded,
                "cannot complete turn after a campaign victor is declared",
            ));
        }
        if self.stage == TurnExecutionStage::Stage2Strategic {
            return Err(FowError::new(
                FowErrorCode::StageViolation,
                "complete_turn is prohibited during Stage 2 strategic orders",
            ));
        }
        let next_epoch = self.check_mutation_overflow_guards()?;

        // Step 2: Capture completing turn/power/side metadata prior to turn advancement.
        let completed_turn = self.world.turn_meta().turn;
        let completed_power = self.world.turn_meta().active_power.clone();
        let completed_side_id = self.active_side_id().clone();

        // Step 3: Advance turn in WorldState without clearing transient reveals, and immediately
        // reset stage, advance world_epoch, and invalidate active caches so later errors cannot
        // leave stale cached views or stage behind.
        let (raw_events, raw_combat_reports) = advance_turn(&mut self.world)?;
        self.stage = TurnExecutionStage::TurnStart;
        self.stage2 = None;
        self.world_epoch = next_epoch;
        self.invalidate_active_caches();

        // Step 4: Eagerly filter turn-end events while completed_side_id's transient reveals remain.
        let _ = ingest_events_and_combat_reports(
            &self.world,
            &mut self.side_logs,
            &completed_side_id,
            &raw_events,
            &raw_combat_reports,
            None,
            self.max_sensor_range,
        );

        // Step 5: Snapshot completed_side_id's turn logs stamped with completed_turn.
        let turn_event_log = self.snapshot_turn_event_log_for(&completed_side_id, completed_turn);
        let combat_reports =
            self.snapshot_combat_report_log_for(&completed_side_id, completed_turn);

        // Step 6: End-of-side-half clearing when no later non-capitulated power remains on side.
        let transient_reveals_cleared =
            if is_last_active_power_on_side(&self.world, &completed_power)? {
                clear_side_transient_reveals(&mut self.world, &completed_side_id)?;
                if let Some(buffer) = self.side_logs.get_mut(&completed_side_id) {
                    buffer.clear();
                }
                true
            } else {
                false
            };

        // Step 7: Prune vacated/inactive neutral buffers and roll over active neutral buffers.
        let next_turn = self.world.turn_meta().turn;
        let next_active_side = self.world.turn_meta().active_side;
        let next_active_power = self.world.turn_meta().active_power.clone();
        self.prune_and_rollover_side_logs(completed_turn, next_turn);

        Ok(EndTurnResult {
            completed_turn,
            completed_power,
            completed_side_id,
            transient_reveals_cleared,
            turn_event_log,
            combat_reports,
            next_turn,
            next_active_side,
            next_active_power,
        })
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

/// Unified Fog-of-War-enforcing simulation engine boundary shared across `testkit::ReferenceEngine`,
/// Cut 4 `GroundSliceEngine`, and Cut 11 `turn_engine` (`RSK-068`).
pub trait SimulationEngine {
    /// Returns the shared immutable [`StaticScenario`].
    fn static_scenario(&self) -> &Arc<StaticScenario>;
    /// Returns the coordinate-free derived [`RoleTopology`].
    fn role_topology(&self) -> &RoleTopology;
    /// Returns the current 1-based campaign turn number.
    fn turn(&self) -> u32;
    /// Returns the currently active playable side.
    fn active_side(&self) -> PlayableSide;
    /// Returns the [`SideId`] of the currently active playable side.
    fn active_side_id(&self) -> &SideId;
    /// Returns the currently active major power identifier.
    fn active_power(&self) -> &MajorPowerId;
    /// Returns the permanent campaign victor, if declared.
    fn victor(&self) -> Option<PlayableSide>;
    /// Returns the current monotonic [`TurnExecutionStage`].
    fn stage(&self) -> TurnExecutionStage;
    /// Computes the canonical [`WorldStateHash`] of the authoritative world state.
    fn state_hash(&self) -> WorldStateHash;

    /// Returns the cached [`FowView`] for `active_side_id` (map-frozen during `Stage2Strategic`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::StageViolation`] if Stage 2 frozen state is absent, or
    /// [`crate::FowErrorCode::IntegerOverflow`] if tracker revisions or safe wire integers overflow.
    fn active_fow_view(&self) -> Result<&FowView, FowError>;

    /// Projects a full-map allowlist [`FowView`] for `side` (map-frozen for `active_side_id`
    /// during `Stage2Strategic`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`],
    /// [`crate::FowErrorCode::StageViolation`] (for non-active sides during `Stage2Strategic`), or
    /// [`crate::FowErrorCode::IntegerOverflow`].
    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError>;

    /// Projects a dynamically AO-bounded [`TheaterFowSlice`] scoped to `major_power_id` and
    /// `theater_node_id` for `side`, expanding subtree anchors by `ao_margin_hexes` (or the crate
    /// default when `None`).
    ///
    /// # Errors
    ///
    /// Enforces §2.4 #5 validation precedence, returning [`crate::FowErrorCode::UnknownSide`],
    /// [`crate::FowErrorCode::InactiveSide`], [`crate::FowErrorCode::StageViolation`],
    /// [`crate::FowErrorCode::UnknownPower`], [`crate::FowErrorCode::OwnershipMismatch`],
    /// [`crate::FowErrorCode::UnknownCommandNode`],
    /// [`crate::FowErrorCode::InvalidCommandNodeKind`], or [`crate::FowErrorCode::IntegerOverflow`].
    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError>;

    /// Projects a viewport-bounded faction [`RenderSlice`] intersecting `viewport` for `side`
    /// (`O(viewport_chunks)` when synced or during `Stage2Strategic`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`],
    /// [`crate::FowErrorCode::StageViolation`], or [`crate::FowErrorCode::IntegerOverflow`].
    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError>;

    /// Returns the Stage 2 map-frozen composite [`Stage2ValidationView`] for active strategic
    /// orders.
    ///
    /// # Errors
    ///
    /// Checks [`crate::FowErrorCode::MatchEnded`] ahead of [`crate::FowErrorCode::StageViolation`].
    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError>;

    /// Projects a live unmasked full-map [`ObserverView`] strictly after `victor().is_some()`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ObserverNotAllowed`] while `victor().is_none()`, or
    /// [`crate::FowErrorCode::IntegerOverflow`].
    fn observer_view(&self) -> Result<ObserverView, FowError>;

    /// Projects a live unmasked viewport [`RenderSlice`] intersecting `viewport` strictly after
    /// `victor().is_some()`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::ObserverNotAllowed`] while `victor().is_none()`, or
    /// [`crate::FowErrorCode::IntegerOverflow`].
    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError>;

    /// Returns `side`'s eagerly filtered [`TurnEventLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::StageViolation`] (for non-active sides during `Stage2Strategic`).
    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError>;

    /// Returns `side`'s eagerly filtered [`CombatReportLog`] snapshot for the current turn.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`], or
    /// [`crate::FowErrorCode::StageViolation`] (for non-active sides during `Stage2Strategic`).
    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError>;

    /// Enters `Stage2Strategic` from `TurnStart`, freezing active-side map visibility and chunks.
    ///
    /// # Errors
    ///
    /// Checks [`crate::FowErrorCode::MatchEnded`] ahead of [`crate::FowErrorCode::StageViolation`],
    /// and returns [`crate::FowErrorCode::IntegerOverflow`] on revision ceiling exhaustion.
    fn begin_stage2(&mut self) -> Result<(), FowError>;

    /// Exits `Stage2Strategic`, refreshes `FowTracker` once for `active_side_id`, transitions to
    /// `LiveExecution`, and returns the refreshed [`FowView`].
    ///
    /// # Errors
    ///
    /// Checks [`crate::FowErrorCode::MatchEnded`] ahead of [`crate::FowErrorCode::StageViolation`],
    /// and returns [`crate::FowErrorCode::IntegerOverflow`] on revision ceiling exhaustion.
    fn finish_stage2(&mut self) -> Result<FowView, FowError>;

    /// Validates `action` read-only with zero `WorldState` clone or mutation (`CINV-4`).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] enforcing §2.4 #8 centralized guard precedence and mounted
    /// domain rules.
    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError>;

    /// Validates and executes `action`, returning active-side filtered events, combat reports, and
    /// live visibility expansion tracking.
    ///
    /// # Errors
    ///
    /// Returns [`ApplyActionError::Validation`] on guard or domain validation failures, or
    /// [`ApplyActionError::Engine`] on overflow or engine execution errors.
    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError>;

    /// Completes the active major power's turn, advances canonical turn order, manages end-of-side
    /// reveal/log clearing, and resets stage to `TurnStart`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::MatchEnded`], [`crate::FowErrorCode::StageViolation`],
    /// [`crate::FowErrorCode::IntegerOverflow`], or underlying simulation advancement errors.
    fn end_turn(&mut self) -> Result<EndTurnResult, FowError>;
}
