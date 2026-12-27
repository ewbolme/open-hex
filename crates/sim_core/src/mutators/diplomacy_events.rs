//! Forward-only weather, diplomacy, belligerency, national gauge, minor-alignment, capitulation,
//! decision-flag, and campaign-event mutators on [`WorldState`] (`INV-2`, `INV-3`, `INV-4`).

use scenario_schema::{
    EventId, InitialAlignment, MajorPowerId, MinorNationId, NationId, WeatherState, WeatherZoneId,
};

use crate::BPS_SCALE;
use crate::checkpoint::resolve_active_entity_controller;
use crate::diplomacy::{MajorPowerState, MinorNationState};
use crate::error::{SimError, SimErrorCode};
use crate::state::WorldState;
use crate::types::GroundUnitLocation;

impl WorldState {
    /// Transitions a major power to `belligerent = true` and propagates war entry to aligned active minors.
    fn set_major_power_belligerent_true(
        &mut self,
        power_id: &MajorPowerId,
    ) -> Result<(), SimError> {
        let power = self
            .diplomacy_weather
            .major_powers
            .get(power_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "major power does not exist")
            })?;
        if power.belligerent || power.capitulated {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "major power is already belligerent or has capitulated",
            ));
        }
        if let Some(power_mut) = self.diplomacy_weather.major_powers.get_mut(power_id) {
            power_mut.belligerent = true;
        }
        for minor_mut in self.diplomacy_weather.minor_nations.values_mut() {
            if minor_mut.controlling_major_power.as_ref() == Some(power_id)
                && !minor_mut.capitulated
            {
                minor_mut.belligerent = true;
            }
        }
        Ok(())
    }

    /// Transitions an aligned minor nation to `belligerent = true` once its controller is belligerent.
    fn set_minor_nation_belligerent_true(
        &mut self,
        minor_id: &MinorNationId,
    ) -> Result<(), SimError> {
        let minor = self
            .diplomacy_weather
            .minor_nations
            .get(minor_id)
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
        if let Some(minor_mut) = self.diplomacy_weather.minor_nations.get_mut(minor_id) {
            minor_mut.belligerent = true;
        }
        Ok(())
    }

    /// Validates `value_bps <= BPS_SCALE` and applies a gauge update to an existing spawned nation.
    fn update_spawned_nation_bps(
        &mut self,
        nation: &NationId,
        value_bps: u16,
        overflow_message: &'static str,
        unspawned_message: &'static str,
        update_major: impl FnOnce(&mut MajorPowerState, u16),
        update_minor: impl FnOnce(&mut MinorNationState, u16),
    ) -> Result<(), SimError> {
        if value_bps > BPS_SCALE {
            return Err(SimError::new(SimErrorCode::OutOfBounds, overflow_message));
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
                update_major(power, value_bps);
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
                        unspawned_message,
                    ));
                }
                update_minor(minor, value_bps);
                Ok(())
            }
        }
    }

    /// Rejects capitulating `nation` while cross-power embarked ground units involve `nation` or its controller.
    fn ensure_no_cross_power_embarked_units(&self, nation: &NationId) -> Result<(), SimError> {
        for unit in self.entities.ground_units.values() {
            let GroundUnitLocation::Embarked { ref task_force_id } = unit.location else {
                continue;
            };
            let task_force = self
                .entities
                .task_forces
                .get(task_force_id)
                .ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::UnknownEntity,
                        "embarked ground unit references unknown task force",
                    )
                })?;
            let unit_controller =
                resolve_active_entity_controller(&self.diplomacy_weather, &unit.owner_nation)?;
            let task_force_controller = resolve_active_entity_controller(
                &self.diplomacy_weather,
                &task_force.owner_nation,
            )?;
            if unit_controller == task_force_controller {
                continue;
            }
            let nation_matches_pair = nation == &unit.owner_nation
                || nation == &task_force.owner_nation
                || matches!(
                    nation,
                    NationId::Major { id }
                        if id == &unit_controller || id == &task_force_controller
                );
            if nation_matches_pair {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "cannot capitulate nation while cross-power embarked ground units remain aboard",
                ));
            }
        }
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
            NationId::Major { id } => self.set_major_power_belligerent_true(id),
            NationId::Minor { id } => self.set_minor_nation_belligerent_true(id),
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
        self.update_spawned_nation_bps(
            nation,
            morale_bps,
            "morale_bps exceeds BPS_SCALE",
            "cannot update morale on an unspawned minor nation",
            |power, value| power.morale_bps = value,
            |minor, value| minor.morale_bps = value,
        )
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
        self.update_spawned_nation_bps(
            nation,
            mobilization_bps,
            "mobilization_bps exceeds BPS_SCALE",
            "cannot update mobilization on an unspawned minor nation",
            |power, value| power.mobilization_bps = value,
            |minor, value| minor.mobilization_bps = value,
        )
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
        let minor_definition = self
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
        if minor_definition.spawnable_midgame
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

    /// Executes a one-way capitulation transition (`false -> true`) on a spawned nation once zero
    /// cross-power embarked ground units involve `nation` or its controlling major power.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::InvalidStateTransition`] with
    /// zero mutation.
    pub fn capitulate_nation(&mut self, nation: &NationId) -> Result<(), SimError> {
        match nation {
            NationId::Major { id } => {
                let power = self.diplomacy_weather.major_powers.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "major power does not exist")
                })?;
                if power.capitulated {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "major power has already capitulated",
                    ));
                }
            }
            NationId::Minor { id } => {
                let minor = self
                    .diplomacy_weather
                    .minor_nations
                    .get(id)
                    .ok_or_else(|| {
                        SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
                    })?;
                if !minor.spawned || minor.capitulated {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "minor nation is unspawned or has already capitulated",
                    ));
                }
            }
        }
        self.ensure_no_cross_power_embarked_units(nation)?;
        match nation {
            NationId::Major { id } => {
                if let Some(power_mut) = self.diplomacy_weather.major_powers.get_mut(id) {
                    power_mut.capitulated = true;
                }
            }
            NationId::Minor { id } => {
                if let Some(minor_mut) = self.diplomacy_weather.minor_nations.get_mut(id) {
                    minor_mut.capitulated = true;
                }
            }
        }
        Ok(())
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
        let event_definition = self
            .static_scenario
            .events()
            .events
            .get(event_id)
            .ok_or_else(|| SimError::new(SimErrorCode::UnknownEntity, "event does not exist"))?;
        if !event_definition.one_shot {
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
        let event_definition = self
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
        let target_matches = event_definition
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
}
