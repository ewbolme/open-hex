//! Forward-only combat-support, transient-reveal, turn-advance, turn-readiness, and victory
//! mutators on [`WorldState`] (`INV-2`, `INV-3`, `INV-4`).

use scenario_schema::{AirWingId, HexId, MajorPowerId, PlayableSide, SideId, TaskForceId, UnitId};

use crate::checkpoint::{
    playable_side_for_id, resolve_controlling_major_power, validate_active_reveal_side,
    validate_combat_support,
};
use crate::error::{SimError, SimErrorCode};
use crate::state::WorldState;
use crate::types::CombatSupportInput;

/// Pre-validated movement and action-readiness updates computed for one major power's forces.
struct PowerReadinessUpdates {
    ground_updates: Vec<(UnitId, u8)>,
    task_force_updates: Vec<(TaskForceId, u8)>,
    air_wing_updates: Vec<AirWingId>,
}

impl WorldState {
    /// Precomputes refreshed movement allowances and readiness targets for all forces controlled by `power`.
    fn collect_power_readiness_updates(
        &self,
        power: &MajorPowerId,
    ) -> Result<PowerReadinessUpdates, SimError> {
        let mut ground_updates: Vec<(UnitId, u8)> = Vec::new();
        for (unit_id, unit) in &self.entities.ground_units {
            if resolve_controlling_major_power(&self.diplomacy_weather, &unit.owner_nation)?
                .as_ref()
                == Some(power)
            {
                let ground_stats = self
                    .static_scenario
                    .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)?;
                ground_updates.push((unit_id.clone(), ground_stats.movement_points));
            }
        }

        let mut task_force_updates: Vec<(TaskForceId, u8)> = Vec::new();
        for (task_force_id, task_force) in &self.entities.task_forces {
            if resolve_controlling_major_power(&self.diplomacy_weather, &task_force.owner_nation)?
                .as_ref()
                == Some(power)
            {
                let mut minimum_speed: u8 = u8::MAX;
                for ship_record in task_force.ships.values() {
                    let naval_stats = self
                        .static_scenario
                        .effective_naval_stats(&ship_record.unit_type_id, ship_record.refit_tier)?;
                    minimum_speed = minimum_speed.min(naval_stats.speed_knots);
                }
                task_force_updates.push((task_force_id.clone(), minimum_speed));
            }
        }

        let mut air_wing_updates: Vec<AirWingId> = Vec::new();
        for (air_wing_id, air_wing) in &self.entities.air_wings {
            if resolve_controlling_major_power(&self.diplomacy_weather, &air_wing.owner_nation)?
                .as_ref()
                == Some(power)
            {
                air_wing_updates.push(air_wing_id.clone());
            }
        }

        Ok(PowerReadinessUpdates {
            ground_updates,
            task_force_updates,
            air_wing_updates,
        })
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

        let updates = self.collect_power_readiness_updates(power)?;

        for (unit_id, full_movement_points) in updates.ground_updates {
            if let Some(unit_mut) = self.entities.ground_units.get_mut(&unit_id) {
                unit_mut.movement_points_remaining = full_movement_points;
                unit_mut.has_acted = false;
            }
        }
        for (task_force_id, minimum_speed) in updates.task_force_updates {
            if let Some(task_force_mut) = self.entities.task_forces.get_mut(&task_force_id) {
                task_force_mut.movement_points_remaining = minimum_speed;
                task_force_mut.has_acted = false;
            }
        }
        for air_wing_id in updates.air_wing_updates {
            if let Some(air_wing_mut) = self.entities.air_wings.get_mut(&air_wing_id) {
                air_wing_mut.has_acted = false;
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
