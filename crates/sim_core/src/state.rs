//! Authoritative [`WorldState`] container, read-only accessors, `16x16` viewport chunk queries,
//! `O(1)` occupancy lookups, and thin delegating convenience wrappers (`CINV-1`, `CINV-2`,
//! `CINV-8`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use scenario_schema::{
    ConvoyRouteId, HexCoord, HexId, MajorPowerId, NationId, PlayableSide, ScenarioBundle,
    SeaZoneId, SideId, TechTierModifiers, TechTrackId, UnitId, UnitTypeId,
};

use crate::CHUNK_SIZE;
use crate::checkpoint::{
    initialize_world_from_static_scenario, resolve_controlling_major_power,
    restore_world_from_checkpoint, validate_all_world_invariants,
};
use crate::diplomacy::{
    DiplomacyWeatherState, DiplomaticStatusView, NationDiplomaticStatus, can_attack_or_raid,
    can_share_friendly_access,
};
use crate::dto::RoleTopology;
use crate::error::{SimError, SimErrorCode};
use crate::math::WorldStateHash;
use crate::spatial::{DynamicChunkRef, DynamicSpatialIndex};
use crate::static_scenario::StaticScenario;
use crate::types::{
    ChunkId, EconomyState, EffectiveAirStats, EffectiveGroundStats, EffectiveNavalStats,
    EntityState, HexDynamicState, HexRect, NationSlot, TurnMetaState, ViewportChunkQuery,
    WorldDynamicState,
};

/// Authoritative ground-truth campaign world state (`CINV-1`, `CINV-2`, `CINV-6`, `CINV-8`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldState {
    pub(crate) static_scenario: Arc<StaticScenario>,
    pub(crate) turn_meta: TurnMetaState,
    pub(crate) hexes: Vec<HexDynamicState>,
    pub(crate) entities: EntityState,
    pub(crate) role_topology: RoleTopology,
    pub(crate) spatial_index: DynamicSpatialIndex,
    pub(crate) economy: EconomyState,
    pub(crate) diplomacy_weather: DiplomacyWeatherState,
    pub(crate) transient_reveals: BTreeMap<SideId, BTreeSet<HexId>>,
}

impl DiplomaticStatusView for WorldState {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.diplomacy_weather.nation_diplomatic_status(nation)
    }
}

impl WorldState {
    /// Crate-private constructor assembling a [`WorldState`] from pre-validated domain parts.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_validated_parts(
        static_scenario: Arc<StaticScenario>,
        turn_meta: TurnMetaState,
        hexes: Vec<HexDynamicState>,
        entities: EntityState,
        role_topology: RoleTopology,
        spatial_index: DynamicSpatialIndex,
        economy: EconomyState,
        diplomacy_weather: DiplomacyWeatherState,
        transient_reveals: BTreeMap<SideId, BTreeSet<HexId>>,
    ) -> Self {
        Self {
            static_scenario,
            turn_meta,
            hexes,
            entities,
            role_topology,
            spatial_index,
            economy,
            diplomacy_weather,
            transient_reveals,
        }
    }

    /// Validates `bundle`, constructs [`StaticScenario`], and initializes Turn 1 `WorldState`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::VersionMismatch`], [`SimErrorCode::InvalidScenario`], or
    /// [`SimErrorCode::IntegerOverflow`] if validation or initialization fails.
    pub fn from_scenario(bundle: ScenarioBundle, match_seed: u64) -> Result<Self, SimError> {
        let static_scenario = StaticScenario::from_bundle(bundle)?;
        Self::from_static_scenario(static_scenario, match_seed)
    }

    /// Initializes Turn 1 `WorldState` from a pre-validated [`StaticScenario`].
    ///
    /// # Errors
    ///
    /// Returns a [`SimError`] if Turn-0 state seeding fails any invariant.
    pub fn from_static_scenario(
        static_scenario: Arc<StaticScenario>,
        match_seed: u64,
    ) -> Result<Self, SimError> {
        initialize_world_from_static_scenario(static_scenario, match_seed)
    }

    /// Re-validates a [`WorldDynamicState`] checkpoint and rebuilds derived spatial and role caches.
    ///
    /// # Errors
    ///
    /// Fails closed with [`SimError`] if any structural, diplomatic, referential, or `CINV-6`
    /// invariant is violated.
    pub fn from_checkpoint(
        static_scenario: Arc<StaticScenario>,
        dynamic_state: WorldDynamicState,
    ) -> Result<Self, SimError> {
        restore_world_from_checkpoint(static_scenario, dynamic_state)
    }

    /// Returns a reference to the shared immutable [`StaticScenario`].
    pub fn static_scenario(&self) -> &Arc<StaticScenario> {
        &self.static_scenario
    }

    /// Extracts a serializable [`WorldDynamicState`] checkpoint excluding derived caches.
    pub fn to_dynamic_state(&self) -> WorldDynamicState {
        WorldDynamicState {
            bundle_hash: self.static_scenario.bundle_hash(),
            nation_table: self.static_scenario.nation_table().to_vec(),
            turn_meta: self.turn_meta.clone(),
            hexes: self.hexes.clone(),
            entities: self.entities.clone(),
            economy: self.economy.clone(),
            diplomacy_weather: self.diplomacy_weather.clone(),
            transient_reveals: self.transient_reveals.clone(),
        }
    }

    /// Computes the canonical binary SHA-256 [`WorldStateHash`] by delegating to
    /// [`crate::compute_world_state_hash`].
    pub fn compute_hash(&self) -> WorldStateHash {
        crate::compute_world_state_hash(self)
    }

    /// Audits all `CINV-6` custody, command-tree, spatial-index, and `RoleTopology` invariants.
    ///
    /// # Errors
    ///
    /// Returns a [`SimError`] if any structural or coherence invariant is broken.
    pub fn verify_cinv6(&self) -> Result<(), SimError> {
        let expected_topology = validate_all_world_invariants(
            &self.static_scenario,
            &self.turn_meta,
            &self.hexes,
            &self.entities,
            &self.economy,
            &self.diplomacy_weather,
            &self.transient_reveals,
        )?;
        if self.role_topology != expected_topology {
            return Err(SimError::new(
                SimErrorCode::RoleTopologyViolation,
                "derived RoleTopology cache diverges from canonical command tree and power_roles",
            ));
        }
        self.spatial_index
            .verify_coherence(&self.static_scenario, &self.entities)?;
        Ok(())
    }

    /// Returns the derived coordinate-free [`RoleTopology`] cache.
    pub fn role_topology(&self) -> &RoleTopology {
        &self.role_topology
    }

    /// Returns authoritative turn metadata.
    pub fn turn_meta(&self) -> &TurnMetaState {
        &self.turn_meta
    }

    /// Returns the dense slice of dynamic per-hex states.
    pub fn hexes(&self) -> &[HexDynamicState] {
        &self.hexes
    }

    /// Returns the dynamic hex state at `hex`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `hex` is out of bounds.
    pub fn hex_dynamic(&self, hex: HexId) -> Result<&HexDynamicState, SimError> {
        let index = usize::try_from(hex.0).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier is out of bounds")
        })?;
        self.hexes.get(index).ok_or_else(|| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier is out of bounds")
        })
    }

    /// Returns canonical entity tables and persisted role bindings.
    pub fn entities(&self) -> &EntityState {
        &self.entities
    }

    /// Returns canonical economy, tech, production, and convoy interdiction state.
    pub fn economy(&self) -> &EconomyState {
        &self.economy
    }

    /// Returns canonical diplomacy, weather, decision flags, and event state.
    pub fn diplomacy_weather(&self) -> &DiplomacyWeatherState {
        &self.diplomacy_weather
    }

    /// Returns per-side transient recon/contact reveal sets.
    pub fn transient_reveals(&self) -> &BTreeMap<SideId, BTreeSet<HexId>> {
        &self.transient_reveals
    }

    /// Resolves `slot` to its [`NationId`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `slot` exceeds `nation_table.len()`.
    pub fn nation_for_slot(&self, slot: NationSlot) -> Result<&NationId, SimError> {
        self.static_scenario.nation_for_slot(slot)
    }

    /// Resolves the controlling [`MajorPowerId`] of `nation` (`Some(id)` for major powers and
    /// aligned minors, `None` for unaligned minors).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `nation` does not exist.
    pub fn controlling_major_power(
        &self,
        nation: &NationId,
    ) -> Result<Option<MajorPowerId>, SimError> {
        resolve_controlling_major_power(&self.diplomacy_weather, nation)
    }

    /// Converts in-bounds `coord` to [`HexId`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `coord` lies outside map dimensions.
    pub fn hex_id(&self, coord: HexCoord) -> Result<HexId, SimError> {
        self.static_scenario.hex_id(coord)
    }

    /// Converts in-bounds `hex` to [`HexCoord`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `hex` lies outside map dimensions.
    pub fn hex_coord(&self, hex: HexId) -> Result<HexCoord, SimError> {
        self.static_scenario.hex_coord(hex)
    }

    /// Returns the currently active [`MajorPowerId`].
    pub fn active_power(&self) -> &MajorPowerId {
        &self.turn_meta.active_power
    }

    /// Returns the currently active [`PlayableSide`].
    pub fn active_side(&self) -> PlayableSide {
        self.turn_meta.active_side
    }

    /// Returns the non-embarked primary ground unit occupying `hex` in `O(1)` time.
    pub fn ground_unit_at(&self, hex: HexId) -> Option<&UnitId> {
        self.spatial_index.ground_unit_at(hex)
    }

    /// Returns the non-embarked primary ground unit occupying `coord` in `O(1)` time.
    pub fn ground_unit_at_coord(&self, coord: HexCoord) -> Option<&UnitId> {
        let hex_id = self.static_scenario.hex_id(coord).ok()?;
        self.ground_unit_at(hex_id)
    }

    /// Returns a read-only borrowed view of the dynamic entity and command-link bucket for
    /// `chunk_id`, or `None` when `chunk_id` is out of bounds.
    pub fn dynamic_chunk(&self, chunk_id: ChunkId) -> Option<DynamicChunkRef<'_>> {
        let chunk_index = usize::try_from(chunk_id.0).ok()?;
        let chunk_entities = self.spatial_index.dynamic_chunk(chunk_index)?;
        Some(DynamicChunkRef {
            ground_units: &chunk_entities.ground_units,
            task_forces: &chunk_entities.task_forces,
            air_wings: &chunk_entities.air_wings,
            port_ships: &chunk_entities.port_ships,
            field_hqs: &chunk_entities.field_hqs,
            fixed_attachments: &chunk_entities.fixed_attachments,
            command_links: &chunk_entities.command_links,
        })
    }

    /// Queries static and dynamic entities across `16x16` chunks intersecting inclusive `rect`.
    pub fn query_viewport_chunks(&self, rect: HexRect) -> ViewportChunkQuery {
        let map_width = self.static_scenario.map_width();
        let map_height = self.static_scenario.map_height();
        if rect.min_x > rect.max_x
            || rect.min_y > rect.max_y
            || rect.min_x >= map_width
            || rect.min_y >= map_height
            || map_width == 0
            || map_height == 0
        {
            return ViewportChunkQuery::default();
        }

        let clamped_max_x = rect.max_x.min(map_width - 1);
        let clamped_max_y = rect.max_y.min(map_height - 1);
        let min_chunk_x = rect.min_x / CHUNK_SIZE;
        let max_chunk_x = clamped_max_x / CHUNK_SIZE;
        let min_chunk_y = rect.min_y / CHUNK_SIZE;
        let max_chunk_y = clamped_max_y / CHUNK_SIZE;
        let chunk_cols = self.static_scenario.chunk_cols();

        let mut result = ViewportChunkQuery::default();
        for chunk_y in min_chunk_y..=max_chunk_y {
            for chunk_x in min_chunk_x..=max_chunk_x {
                let chunk_id_u32 = u32::from(chunk_y) * u32::from(chunk_cols) + u32::from(chunk_x);
                result.chunk_ids.push(ChunkId(chunk_id_u32));
                let chunk_index =
                    usize::from(chunk_y) * usize::from(chunk_cols) + usize::from(chunk_x);
                if let Some(static_chunk) = self.static_scenario.static_chunk(chunk_index) {
                    result
                        .weather_zones
                        .extend(static_chunk.weather_zones.iter().cloned());
                    result
                        .sea_zones
                        .extend(static_chunk.sea_zones.iter().cloned());
                    result
                        .convoy_routes
                        .extend(static_chunk.convoy_routes.iter().cloned());
                }
                if let Some(dynamic_chunk) = self.spatial_index.dynamic_chunk(chunk_index) {
                    result
                        .ground_units
                        .extend(dynamic_chunk.ground_units.iter().cloned());
                    result
                        .task_forces
                        .extend(dynamic_chunk.task_forces.iter().cloned());
                    result
                        .air_wings
                        .extend(dynamic_chunk.air_wings.iter().cloned());
                    result
                        .port_ships
                        .extend(dynamic_chunk.port_ships.iter().cloned());
                    result
                        .field_hqs
                        .extend(dynamic_chunk.field_hqs.iter().cloned());
                    result
                        .fixed_attachments
                        .extend(dynamic_chunk.fixed_attachments.iter().cloned());
                    result
                        .command_links
                        .extend(dynamic_chunk.command_links.iter().cloned());
                }
            }
        }
        result
    }

    /// Convenience wrapper delegating to [`can_attack_or_raid`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] if either nation does not exist.
    pub fn can_attack_or_raid(
        &self,
        actor: &MajorPowerId,
        target: &NationId,
    ) -> Result<bool, SimError> {
        can_attack_or_raid(self, actor, target)
    }

    /// Convenience wrapper delegating to [`can_share_friendly_access`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] if either nation does not exist.
    pub fn can_share_friendly_access(
        &self,
        actor: &MajorPowerId,
        territory_owner: &NationId,
    ) -> Result<bool, SimError> {
        can_share_friendly_access(self, actor, territory_owner)
    }

    /// Convenience wrapper delegating to [`StaticScenario::is_in_enemy_zoc`] over authoritative
    /// ground-unit occupancy.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`].
    pub fn is_in_enemy_zoc(
        &self,
        hex: HexId,
        moving_power: &MajorPowerId,
    ) -> Result<bool, SimError> {
        if !self
            .diplomacy_weather
            .major_powers
            .contains_key(moving_power)
        {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "moving major power does not exist",
            ));
        }
        self.static_scenario.is_in_enemy_zoc(hex, |neighbor_hex| {
            let Some(unit_id) = self.ground_unit_at(neighbor_hex) else {
                return false;
            };
            let Some(unit) = self.entities.ground_units.get(unit_id) else {
                return false;
            };
            self.can_attack_or_raid(moving_power, &unit.owner_nation)
                .unwrap_or(false)
        })
    }

    /// Validates `power` exists and resolves its unlocked tier for an optional unit `tech_track`
    /// (`0` when absent).
    fn resolve_power_unit_tier(
        &self,
        power: &MajorPowerId,
        tech_track: Option<&TechTrackId>,
    ) -> Result<u8, SimError> {
        if !self.diplomacy_weather.major_powers.contains_key(power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }
        match tech_track {
            Some(track) => self.unlocked_tech_tier(power, track),
            None => Ok(0),
        }
    }

    /// Convenience wrapper delegating to [`StaticScenario::is_hex_in_airfield_range`] using
    /// `owner_power`'s currently unlocked tech tier.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::OutOfBounds`], or
    /// [`SimErrorCode::InvalidStateTransition`].
    pub fn is_hex_in_airfield_range(
        &self,
        airfield_hex: HexId,
        target_hex: HexId,
        owner_power: &MajorPowerId,
        air_wing_type_id: &UnitTypeId,
    ) -> Result<bool, SimError> {
        let tech_track = self
            .static_scenario
            .unit_types()
            .air
            .get(air_wing_type_id)
            .and_then(|air_definition| air_definition.tech_track.as_ref());
        let tier = self.resolve_power_unit_tier(owner_power, tech_track)?;
        self.static_scenario.is_hex_in_airfield_range(
            airfield_hex,
            target_hex,
            air_wing_type_id,
            tier,
        )
    }

    /// Convenience wrapper delegating to [`StaticScenario::are_sea_zones_adjacent`].
    pub fn are_sea_zones_adjacent(&self, a: &SeaZoneId, b: &SeaZoneId) -> bool {
        self.static_scenario.are_sea_zones_adjacent(a, b)
    }

    /// Convenience wrapper delegating to [`StaticScenario::port_adjacent_sea_zones`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `port_hex` is out of bounds.
    pub fn port_adjacent_sea_zones(
        &self,
        port_hex: HexId,
    ) -> Result<BTreeSet<SeaZoneId>, SimError> {
        self.static_scenario.port_adjacent_sea_zones(port_hex)
    }

    /// Convenience wrapper delegating to [`StaticScenario::convoy_route_sea_zones`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `route_id` does not exist.
    pub fn convoy_route_sea_zones(
        &self,
        route_id: &ConvoyRouteId,
    ) -> Result<&[SeaZoneId], SimError> {
        self.static_scenario.convoy_route_sea_zones(route_id)
    }

    /// Returns `power`'s current unlocked tier for `track` (`0` when absent).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `power` or `track` does not exist.
    pub fn unlocked_tech_tier(
        &self,
        power: &MajorPowerId,
        track: &TechTrackId,
    ) -> Result<u8, SimError> {
        if !self.diplomacy_weather.major_powers.contains_key(power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }
        if !self.static_scenario.tech().tracks.contains_key(track) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "tech track does not exist",
            ));
        }
        Ok(self
            .economy
            .unlocked_tech_tier
            .get(power)
            .and_then(|tracks| tracks.get(track).copied())
            .unwrap_or(0))
    }

    /// Convenience wrapper delegating to [`StaticScenario::effective_tech_modifiers`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`].
    pub fn effective_tech_modifiers(
        &self,
        power: &MajorPowerId,
        track: &TechTrackId,
    ) -> Result<TechTierModifiers, SimError> {
        let tier = self.unlocked_tech_tier(power, track)?;
        self.static_scenario.effective_tech_modifiers(track, tier)
    }

    /// Convenience wrapper delegating to [`StaticScenario::effective_ground_stats`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`].
    pub fn effective_ground_stats(
        &self,
        power: &MajorPowerId,
        unit_type_id: &UnitTypeId,
    ) -> Result<EffectiveGroundStats, SimError> {
        let tech_track = self
            .static_scenario
            .unit_types()
            .ground
            .get(unit_type_id)
            .and_then(|ground_definition| ground_definition.tech_track.as_ref());
        let tier = self.resolve_power_unit_tier(power, tech_track)?;
        self.static_scenario
            .effective_ground_stats(unit_type_id, tier)
    }

    /// Convenience wrapper delegating to [`StaticScenario::effective_naval_stats`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`].
    pub fn effective_naval_stats(
        &self,
        power: &MajorPowerId,
        unit_type_id: &UnitTypeId,
    ) -> Result<EffectiveNavalStats, SimError> {
        let tech_track = self
            .static_scenario
            .unit_types()
            .naval
            .get(unit_type_id)
            .and_then(|naval_definition| naval_definition.tech_track.as_ref());
        let tier = self.resolve_power_unit_tier(power, tech_track)?;
        self.static_scenario
            .effective_naval_stats(unit_type_id, tier)
    }

    /// Convenience wrapper delegating to [`StaticScenario::effective_air_stats`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`].
    pub fn effective_air_stats(
        &self,
        power: &MajorPowerId,
        unit_type_id: &UnitTypeId,
    ) -> Result<EffectiveAirStats, SimError> {
        let tech_track = self
            .static_scenario
            .unit_types()
            .air
            .get(unit_type_id)
            .and_then(|air_definition| air_definition.tech_track.as_ref());
        let tier = self.resolve_power_unit_tier(power, tech_track)?;
        self.static_scenario.effective_air_stats(unit_type_id, tier)
    }

    /// Convenience wrapper delegating to [`StaticScenario::effective_ic_efficiency_bps`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`].
    pub fn effective_ic_efficiency_bps(&self, power: &MajorPowerId) -> Result<i32, SimError> {
        if !self.diplomacy_weather.major_powers.contains_key(power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }
        let empty = BTreeMap::new();
        let unlocked = self.economy.unlocked_tech_tier.get(power).unwrap_or(&empty);
        self.static_scenario.effective_ic_efficiency_bps(unlocked)
    }
}
