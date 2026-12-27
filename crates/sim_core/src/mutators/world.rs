//! Forward-only shared-field hex, economy, technology, production, convoy, weather, diplomacy,
//! event, combat-support, transient-reveal, turn-lifecycle, readiness, and victory mutators on
//! [`WorldState`] (`INV-2`, `INV-3`, `INV-4`).

use scenario_schema::{
    AirWingId, CommandNodeKind, ConvoyRouteId, EventId, HexId, InitialAlignment, MajorPowerId,
    MinorNationId, NationId, PlayableSide, SideId, TaskForceId, TechTrackId, UnitId, WeatherState,
    WeatherZoneId,
};

use crate::BPS_SCALE;
use crate::checkpoint::{
    playable_side_for_id, resolve_controlling_major_power, validate_active_reveal_side,
    validate_combat_support, validate_production_queue_item,
};
use crate::error::{SimError, SimErrorCode};
use crate::math::normalize_material_map;
use crate::state::WorldState;
use crate::types::{CombatSupportInput, PowerEconomyState, ProductionQueueItem};

impl WorldState {
    /// Validates `hex` is an in-bounds land hex and returns its dense arena index.
    fn land_hex_index(&self, hex: HexId) -> Result<usize, SimError> {
        let static_hex = self.static_scenario.static_hex(hex)?;
        if !static_hex.terrain.is_land() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "hex mutator requires a land hex",
            ));
        }
        usize::try_from(hex.0).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier is out of bounds")
        })
    }

    /// Sets or clears (`None`) ownership on a land hex while rejecting unspawned minors and
    /// preventing clearing ownership on hexes holding factories, `FieldHq`s, or attachments.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`],
    /// [`SimErrorCode::UnknownEntity`], or [`SimErrorCode::InvalidStateTransition`] with zero
    /// mutation.
    pub fn set_hex_owner(&mut self, hex: HexId, owner: Option<NationId>) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        let hex_coord = self.static_scenario.hex_coord(hex)?;

        let resolved_slot = match owner {
            Some(ref nation) => {
                match nation {
                    NationId::Major { id } => {
                        if !self.diplomacy_weather.major_powers.contains_key(id) {
                            return Err(SimError::new(
                                SimErrorCode::UnknownEntity,
                                "hex owner major power does not exist",
                            ));
                        }
                    }
                    NationId::Minor { id } => {
                        let minor =
                            self.diplomacy_weather
                                .minor_nations
                                .get(id)
                                .ok_or_else(|| {
                                    SimError::new(
                                        SimErrorCode::UnknownEntity,
                                        "hex owner minor nation does not exist",
                                    )
                                })?;
                        if !minor.spawned {
                            return Err(SimError::new(
                                SimErrorCode::InvalidStateTransition,
                                "unspawned minor nation cannot own hexes",
                            ));
                        }
                    }
                }
                Some(self.static_scenario.nation_slot(nation).ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::UnknownEntity,
                        "hex owner missing from nation intern table",
                    )
                })?)
            }
            None => {
                let hex_dyn = self.hex_dynamic(hex)?;
                if hex_dyn.civilian_factories > 0 || hex_dyn.military_factories > 0 {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "cannot clear owner on a land hex holding factories",
                    ));
                }
                let has_field_hq = self.entities.command_nodes.values().any(|node| {
                    matches!(node.kind, CommandNodeKind::FieldHq { hex: hq_coord } if hq_coord == hex_coord)
                });
                if has_field_hq {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "cannot clear owner on a land hex holding an active FieldHq",
                    ));
                }
                let has_attachment = self
                    .entities
                    .fixed_attachments
                    .values()
                    .any(|attachment| attachment.hex == hex);
                if has_attachment {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "cannot clear owner on a land hex holding a fixed attachment",
                    ));
                }
                None
            }
        };

        if let Some(hex_mut) = self.hexes.get_mut(hex_index) {
            hex_mut.owner = resolved_slot;
        }
        Ok(())
    }

    /// Sets civilian and military factory counts on an owned land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn set_hex_factories(
        &mut self,
        hex: HexId,
        civilian_factories: u16,
        military_factories: u16,
    ) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if self.hex_dynamic(hex)?.owner.is_none() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot set factories on an unowned land hex",
            ));
        }
        if let Some(hex_mut) = self.hexes.get_mut(hex_index) {
            hex_mut.civilian_factories = civilian_factories;
            hex_mut.military_factories = military_factories;
        }
        Ok(())
    }

    /// Sets `mine_developed` on a land hex (requiring `hex` in `deposit_hexes` when `true`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn set_hex_mine_developed(&mut self, hex: HexId, developed: bool) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if developed && !self.static_scenario.deposit_hexes().contains_key(&hex) {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot develop a mine on a hex without a resource deposit",
            ));
        }
        if let Some(hex_mut) = self.hexes.get_mut(hex_index) {
            hex_mut.mine_developed = developed;
        }
        Ok(())
    }

    /// Sets `fort_level` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_fort_level(&mut self, hex: HexId, fort_level: u8) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_mut) = self.hexes.get_mut(hex_index) {
            hex_mut.fort_level = fort_level;
        }
        Ok(())
    }

    /// Sets `infra_damage` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_infra_damage(&mut self, hex: HexId, infra_damage: u16) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_mut) = self.hexes.get_mut(hex_index) {
            hex_mut.infra_damage = infra_damage;
        }
        Ok(())
    }

    /// Sets `supply_level` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_supply_level(&mut self, hex: HexId, supply_level: u16) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_mut) = self.hexes.get_mut(hex_index) {
            hex_mut.supply_level = supply_level;
        }
        Ok(())
    }

    /// Sets `air_interdiction` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_air_interdiction(
        &mut self,
        hex: HexId,
        air_interdiction: u16,
    ) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_mut) = self.hexes.get_mut(hex_index) {
            hex_mut.air_interdiction = air_interdiction;
        }
        Ok(())
    }

    /// Replaces `power`'s economy stockpiles after validating non-negative quantities,
    /// `last_ic_headroom_bps <= BPS_SCALE`, and normalizing `materials` (stripping explicit `0`s).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn set_power_economy(
        &mut self,
        power: &MajorPowerId,
        mut state: PowerEconomyState,
    ) -> Result<(), SimError> {
        if !self.diplomacy_weather.major_powers.contains_key(power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }
        if state.fuel < 0 || state.manpower < 0 || state.available_ic < 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "power economy fuel, manpower, and available_ic must be non-negative",
            ));
        }
        if state.last_ic_headroom_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "last_ic_headroom_bps exceeds BPS_SCALE",
            ));
        }
        normalize_material_map(&mut state.materials)?;

        self.economy.stockpiles.insert(power.clone(), state);
        Ok(())
    }

    /// Monotonically advances `power`'s unlocked tier on `track` (`current_tier < new_tier <= max_tier`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::OutOfBounds`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn advance_unlocked_tech_tier(
        &mut self,
        power: &MajorPowerId,
        track: &TechTrackId,
        new_tier: u8,
    ) -> Result<(), SimError> {
        if !self.diplomacy_weather.major_powers.contains_key(power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }
        let track_def = self
            .static_scenario
            .tech()
            .tracks
            .get(track)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "tech track does not exist")
            })?;
        if new_tier > track_def.max_tier {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "new tech tier exceeds track max_tier",
            ));
        }
        let current_tier = self.unlocked_tech_tier(power, track)?;
        if new_tier <= current_tier {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "unlocked tech tier must advance strictly monotonically",
            ));
        }
        self.economy
            .unlocked_tech_tier
            .entry(power.clone())
            .or_default()
            .insert(track.clone(), new_tier);
        Ok(())
    }

    /// Sets non-negative research IC progress for `(power, track)`, stripping zero entries and
    /// empty inner maps for canonical normalization.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::InvalidStateTransition`] with
    /// zero mutation.
    pub fn set_tech_progress_ic(
        &mut self,
        power: &MajorPowerId,
        track: &TechTrackId,
        progress_ic: i64,
    ) -> Result<(), SimError> {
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
        if progress_ic < 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "tech progress IC must be non-negative",
            ));
        }
        if progress_ic == 0 {
            if let Some(tracks) = self.economy.tech_progress_ic.get_mut(power) {
                tracks.remove(track);
                if tracks.is_empty() {
                    self.economy.tech_progress_ic.remove(power);
                }
            }
        } else {
            self.economy
                .tech_progress_ic
                .entry(power.clone())
                .or_default()
                .insert(track.clone(), progress_ic);
        }
        Ok(())
    }

    /// Replaces `power`'s production queue after validating all queued items (permitting an empty
    /// `Vec::new()` even when `power` has capitulated for `RSK-133` cleanup).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidTerrain`],
    /// [`SimErrorCode::CommandTreeViolation`], or [`SimErrorCode::InvalidStateTransition`] with
    /// zero mutation.
    pub fn set_production_queue(
        &mut self,
        power: &MajorPowerId,
        queue: Vec<ProductionQueueItem>,
    ) -> Result<(), SimError> {
        if !self.diplomacy_weather.major_powers.contains_key(power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }
        for item in &queue {
            validate_production_queue_item(
                &self.static_scenario,
                &self.diplomacy_weather,
                &self.entities.command_nodes,
                power,
                item,
                true,
            )?;
        }
        self.economy.production_queue.insert(power.clone(), queue);
        Ok(())
    }

    /// Updates convoy interdiction basis points (`0..=BPS_SCALE`) on an existing convoy route.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn set_convoy_interdiction_bps(
        &mut self,
        route_id: &ConvoyRouteId,
        interdiction_bps: u16,
    ) -> Result<(), SimError> {
        if !self.static_scenario.convoy_routes().contains_key(route_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "convoy route does not exist",
            ));
        }
        if interdiction_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "convoy interdiction exceeds BPS_SCALE",
            ));
        }
        self.economy
            .convoy_interdiction_bps
            .insert(route_id.clone(), interdiction_bps);
        Ok(())
    }

    /// Sets the active seasonal weather state for an existing weather zone.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `zone_id` does not exist.
    pub fn set_weather_zone_state(
        &mut self,
        zone_id: &WeatherZoneId,
        weather: WeatherState,
    ) -> Result<(), SimError> {
        let entry = self
            .diplomacy_weather
            .weather_zones
            .get_mut(zone_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "weather zone does not exist")
            })?;
        *entry = weather;
        Ok(())
    }

    /// Executes a one-way transition to `belligerent = true`, atomically propagating belligerency
    /// strictly to all aligned non-capitulated minors when targeting a `MajorPower`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::BelligerentRequired`] with zero mutation.
    pub fn set_nation_belligerent_true(&mut self, nation: &NationId) -> Result<(), SimError> {
        match nation {
            NationId::Major { id } => {
                let power = self.diplomacy_weather.major_powers.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "major power does not exist")
                })?;
                if power.belligerent || power.capitulated {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "major power is already belligerent or has capitulated",
                    ));
                }
                if let Some(power_mut) = self.diplomacy_weather.major_powers.get_mut(id) {
                    power_mut.belligerent = true;
                }
                for minor_mut in self.diplomacy_weather.minor_nations.values_mut() {
                    if minor_mut.controlling_major_power.as_ref() == Some(id)
                        && !minor_mut.capitulated
                    {
                        minor_mut.belligerent = true;
                    }
                }
                Ok(())
            }
            NationId::Minor { id } => {
                let minor = self
                    .diplomacy_weather
                    .minor_nations
                    .get(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
                    })?;
                if !minor.spawned || minor.belligerent || minor.capitulated {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "minor nation is unspawned, capitulated, or already belligerent",
                    ));
                }
                let controller_id = minor.controlling_major_power.as_ref().ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "unaligned minor nation cannot enter war directly",
                    )
                })?;
                let controller = self
                    .diplomacy_weather
                    .major_powers
                    .get(controller_id)
                    .ok_or_else(|| {
                        SimError::new(
                            SimErrorCode::UnknownEntity,
                            "controlling major power does not exist",
                        )
                    })?;
                if !controller.belligerent {
                    return Err(SimError::new(
                        SimErrorCode::BelligerentRequired,
                        "minor nation cannot become belligerent while controlling major power is not belligerent",
                    ));
                }
                if let Some(minor_mut) = self.diplomacy_weather.minor_nations.get_mut(id) {
                    minor_mut.belligerent = true;
                }
                Ok(())
            }
        }
    }

    /// Updates national morale (`0..=BPS_SCALE`) on an existing spawned nation.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::UnknownEntity`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn set_nation_morale_bps(
        &mut self,
        nation: &NationId,
        morale_bps: u16,
    ) -> Result<(), SimError> {
        if morale_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "morale_bps exceeds BPS_SCALE",
            ));
        }
        match nation {
            NationId::Major { id } => {
                let power = self
                    .diplomacy_weather
                    .major_powers
                    .get_mut(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "major power does not exist")
                    })?;
                power.morale_bps = morale_bps;
                Ok(())
            }
            NationId::Minor { id } => {
                let minor = self
                    .diplomacy_weather
                    .minor_nations
                    .get_mut(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
                    })?;
                if !minor.spawned {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "cannot update morale on an unspawned minor nation",
                    ));
                }
                minor.morale_bps = morale_bps;
                Ok(())
            }
        }
    }

    /// Updates national mobilization (`0..=BPS_SCALE`) on an existing spawned nation.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::UnknownEntity`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn set_nation_mobilization_bps(
        &mut self,
        nation: &NationId,
        mobilization_bps: u16,
    ) -> Result<(), SimError> {
        if mobilization_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "mobilization_bps exceeds BPS_SCALE",
            ));
        }
        match nation {
            NationId::Major { id } => {
                let power = self
                    .diplomacy_weather
                    .major_powers
                    .get_mut(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "major power does not exist")
                    })?;
                power.mobilization_bps = mobilization_bps;
                Ok(())
            }
            NationId::Minor { id } => {
                let minor = self
                    .diplomacy_weather
                    .minor_nations
                    .get_mut(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
                    })?;
                if !minor.spawned {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "cannot update mobilization on an unspawned minor nation",
                    ));
                }
                minor.mobilization_bps = mobilization_bps;
                Ok(())
            }
        }
    }

    /// Updates diplomatic lean for an unaligned, non-`spawnable_midgame`, non-capitulated minor,
    /// normalizing `Some(InitialAlignment { bps: 0, .. })` to `None`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn set_minor_alignment(
        &mut self,
        minor_id: &MinorNationId,
        alignment: Option<InitialAlignment>,
    ) -> Result<(), SimError> {
        let minor_def = self
            .static_scenario
            .minor_nation_defs()
            .get(minor_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
            })?;
        let minor = self
            .diplomacy_weather
            .minor_nations
            .get(minor_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
            })?;
        if minor_def.spawnable_midgame
            || !minor.spawned
            || minor.controlling_major_power.is_some()
            || minor.capitulated
        {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "alignment lean applies only to spawned, unaligned, non-capitulated minors",
            ));
        }
        let normalized_alignment = match alignment {
            Some(entry) => {
                if entry.bps > BPS_SCALE {
                    return Err(SimError::new(
                        SimErrorCode::OutOfBounds,
                        "minor alignment bps exceeds BPS_SCALE",
                    ));
                }
                if entry.bps == 0 { None } else { Some(entry) }
            }
            None => None,
        };
        if let Some(minor_mut) = self.diplomacy_weather.minor_nations.get_mut(minor_id) {
            minor_mut.alignment = normalized_alignment;
        }
        Ok(())
    }

    /// Executes a one-way capitulation transition (`false -> true`) on a spawned nation.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::InvalidStateTransition`] with
    /// zero mutation.
    pub fn capitulate_nation(&mut self, nation: &NationId) -> Result<(), SimError> {
        match nation {
            NationId::Major { id } => {
                let power = self
                    .diplomacy_weather
                    .major_powers
                    .get_mut(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "major power does not exist")
                    })?;
                if power.capitulated {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "major power has already capitulated",
                    ));
                }
                power.capitulated = true;
                Ok(())
            }
            NationId::Minor { id } => {
                let minor = self
                    .diplomacy_weather
                    .minor_nations
                    .get_mut(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
                    })?;
                if !minor.spawned || minor.capitulated {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "minor nation is unspawned or has already capitulated",
                    ));
                }
                minor.capitulated = true;
                Ok(())
            }
        }
    }

    /// Sets or clears (`false`) a scenario decision flag after validating string hygiene.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::InvalidStateTransition`] if `flag` fails key hygiene checks.
    pub fn set_decision_flag(&mut self, flag: &str, value: bool) -> Result<(), SimError> {
        if !scenario_schema::is_valid_key_string(flag) {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "decision flag key violates string hygiene policy",
            ));
        }
        if value {
            self.diplomacy_weather
                .decision_flags
                .insert(flag.to_owned(), true);
        } else {
            self.diplomacy_weather.decision_flags.remove(flag);
        }
        Ok(())
    }

    /// Marks an existing `one_shot` declarative event as fired (strictly once).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::InvalidStateTransition`] with
    /// zero mutation.
    pub fn mark_one_shot_event_fired(&mut self, event_id: &EventId) -> Result<(), SimError> {
        let event_def = self
            .static_scenario
            .events()
            .events
            .get(event_id)
            .ok_or_else(|| SimError::new(SimErrorCode::UnknownEntity, "event does not exist"))?;
        if !event_def.one_shot {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot mark a recurring event in fired_one_shot_events",
            ));
        }
        if self
            .diplomacy_weather
            .fired_one_shot_events
            .contains(event_id)
        {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "one-shot event has already fired",
            ));
        }
        self.diplomacy_weather
            .fired_one_shot_events
            .insert(event_id.clone());
        Ok(())
    }

    /// Registers a pending decision prompt for `event_id` targeting `power`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::InvalidStateTransition`] with
    /// zero mutation.
    pub fn set_pending_decision(
        &mut self,
        event_id: EventId,
        power: MajorPowerId,
    ) -> Result<(), SimError> {
        let event_def = self
            .static_scenario
            .events()
            .events
            .get(&event_id)
            .ok_or_else(|| SimError::new(SimErrorCode::UnknownEntity, "event does not exist"))?;
        if !self.diplomacy_weather.major_powers.contains_key(&power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "target major power does not exist",
            ));
        }
        let target_matches = event_def
            .decision_prompt
            .as_ref()
            .is_some_and(|prompt| prompt.target_major_power == power);
        if !target_matches {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "decision prompt target_major_power does not match power",
            ));
        }
        self.diplomacy_weather
            .pending_decisions
            .insert(event_id, power);
        Ok(())
    }

    /// Clears a pending decision entry for an existing `event_id`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `event_id` does not exist in scenario events.
    pub fn clear_pending_decision(&mut self, event_id: &EventId) -> Result<(), SimError> {
        if !self.static_scenario.events().events.contains_key(event_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "event does not exist",
            ));
        }
        self.diplomacy_weather.pending_decisions.remove(event_id);
        Ok(())
    }

    /// Attaches validated combined-arms [`CombatSupportInput`] onto `turn_meta.combat_support`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`],
    /// [`SimErrorCode::UnknownEntity`], or [`SimErrorCode::ImmutableSideViolation`] with zero
    /// mutation.
    pub fn set_combat_support(&mut self, support: CombatSupportInput) -> Result<(), SimError> {
        validate_combat_support(
            &self.static_scenario,
            &self.diplomacy_weather,
            &self.entities,
            &support,
        )?;
        self.turn_meta.combat_support = Some(support);
        Ok(())
    }

    /// Clears `turn_meta.combat_support` to `None`.
    pub fn clear_combat_support(&mut self) {
        self.turn_meta.combat_support = None;
    }

    /// Records transient recon/contact reveals for an active `side` across in-bounds `hexes`
    /// without inserting empty sets.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn apply_transient_reveals(
        &mut self,
        side: &SideId,
        hexes: &[HexId],
    ) -> Result<(), SimError> {
        validate_active_reveal_side(&self.static_scenario, &self.diplomacy_weather, side)?;
        for &hex in hexes {
            let _ = self.static_scenario.static_hex(hex)?;
        }
        if !hexes.is_empty() {
            let entry = self.transient_reveals.entry(side.clone()).or_default();
            entry.extend(hexes.iter().copied());
        }
        Ok(())
    }

    /// Clears all transient reveals for an active `side`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::InvalidStateTransition`] when
    /// `side` is unknown or an inactive/vacated neutral side.
    pub fn clear_transient_reveals(&mut self, side: &SideId) -> Result<(), SimError> {
        validate_active_reveal_side(&self.static_scenario, &self.diplomacy_weather, side)?;
        self.transient_reveals.remove(side);
        Ok(())
    }

    /// Advances turn metadata to `(next_turn, next_active_side, next_active_power)` and clears
    /// `turn_meta.combat_support = None`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::InvalidStateTransition`], [`SimErrorCode::UnknownEntity`],
    /// [`SimErrorCode::ImmutableSideViolation`], or [`SimErrorCode::IntegerOverflow`] with zero
    /// mutation.
    pub fn advance_turn(
        &mut self,
        next_turn: u32,
        next_active_side: PlayableSide,
        next_active_power: MajorPowerId,
    ) -> Result<(), SimError> {
        if self.turn_meta.victor.is_some() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot advance turn after victory has been declared",
            ));
        }
        let next_power_state = self
            .diplomacy_weather
            .major_powers
            .get(&next_active_power)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "next_active_power does not exist",
                )
            })?;
        if playable_side_for_id(&self.static_scenario, &next_power_state.side_id)
            != Some(next_active_side)
        {
            return Err(SimError::new(
                SimErrorCode::ImmutableSideViolation,
                "next_active_power does not belong to next_active_side",
            ));
        }
        if next_power_state.capitulated {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "capitulated major power cannot become active",
            ));
        }

        if next_turn != self.turn_meta.turn {
            let incremented = self.turn_meta.turn.checked_add(1).ok_or_else(|| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "turn counter overflowed u32::MAX",
                )
            })?;
            if next_turn != incremented {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "next_turn must equal current turn or current turn + 1",
                ));
            }
        }

        self.turn_meta.turn = next_turn;
        self.turn_meta.active_side = next_active_side;
        self.turn_meta.active_power = next_active_power;
        self.turn_meta.combat_support = None;
        Ok(())
    }

    /// Resets `has_acted = false` and refills `movement_points_remaining` across all active ground
    /// units, task forces, and air wings controlled by `power` (including its aligned minors).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn refresh_power_turn_readiness(&mut self, power: &MajorPowerId) -> Result<(), SimError> {
        if !self.diplomacy_weather.major_powers.contains_key(power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }

        let mut ground_updates: Vec<(UnitId, u8)> = Vec::new();
        for (unit_id, unit) in &self.entities.ground_units {
            if resolve_controlling_major_power(&self.diplomacy_weather, &unit.owner_nation)?
                .as_ref()
                == Some(power)
            {
                let stats = self
                    .static_scenario
                    .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)?;
                ground_updates.push((unit_id.clone(), stats.movement_points));
            }
        }

        let mut task_force_updates: Vec<(TaskForceId, u8)> = Vec::new();
        for (task_force_id, task_force) in &self.entities.task_forces {
            if resolve_controlling_major_power(&self.diplomacy_weather, &task_force.owner_nation)?
                .as_ref()
                == Some(power)
            {
                let mut min_speed: u8 = u8::MAX;
                for ship_record in task_force.ships.values() {
                    let stats = self
                        .static_scenario
                        .effective_naval_stats(&ship_record.unit_type_id, ship_record.refit_tier)?;
                    min_speed = min_speed.min(stats.speed_knots);
                }
                task_force_updates.push((task_force_id.clone(), min_speed));
            }
        }

        let mut air_wing_updates: Vec<AirWingId> = Vec::new();
        for (wing_id, wing) in &self.entities.air_wings {
            if resolve_controlling_major_power(&self.diplomacy_weather, &wing.owner_nation)?
                .as_ref()
                == Some(power)
            {
                air_wing_updates.push(wing_id.clone());
            }
        }

        for (unit_id, full_mp) in ground_updates {
            if let Some(unit_mut) = self.entities.ground_units.get_mut(&unit_id) {
                unit_mut.movement_points_remaining = full_mp;
                unit_mut.has_acted = false;
            }
        }
        for (task_force_id, min_speed) in task_force_updates {
            if let Some(tf_mut) = self.entities.task_forces.get_mut(&task_force_id) {
                tf_mut.movement_points_remaining = min_speed;
                tf_mut.has_acted = false;
            }
        }
        for wing_id in air_wing_updates {
            if let Some(wing_mut) = self.entities.air_wings.get_mut(&wing_id) {
                wing_mut.has_acted = false;
            }
        }
        Ok(())
    }

    /// Declares a permanent one-way campaign victor (`None -> Some(victor)`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::InvalidStateTransition`] if a victor has already been set.
    pub fn set_victor(&mut self, victor: PlayableSide) -> Result<(), SimError> {
        if self.turn_meta.victor.is_some() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "campaign victor has already been set",
            ));
        }
        self.turn_meta.victor = Some(victor);
        Ok(())
    }
}
