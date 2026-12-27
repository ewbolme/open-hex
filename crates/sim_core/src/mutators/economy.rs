//! Forward-only economy stockpile, technology progression, production queue, and convoy
//! interdiction mutators on [`WorldState`] (`INV-3`, `INV-4`).

use scenario_schema::{ConvoyRouteId, MajorPowerId, TechTrackId};

use crate::BPS_SCALE;
use crate::checkpoint::validate_production_queue_item;
use crate::error::{SimError, SimErrorCode};
use crate::math::normalize_material_map;
use crate::state::WorldState;
use crate::types::{PowerEconomyState, ProductionQueueItem};

impl WorldState {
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
        let track_definition = self
            .static_scenario
            .tech()
            .tracks
            .get(track)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "tech track does not exist")
            })?;
        if new_tier > track_definition.max_tier {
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

    /// Replaces `power`'s production queue after validating all queued items.
    ///
    /// Rejects non-empty queues when `power` has capitulated while still permitting empty
    /// `Vec::new()` cleanup on capitulated powers (`RSK-133`).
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
        let power_state = self
            .diplomacy_weather
            .major_powers
            .get(power)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "major power does not exist")
            })?;
        if power_state.capitulated && !queue.is_empty() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "capitulated major power cannot enqueue production items",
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
}
