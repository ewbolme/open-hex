//! Forward-only `CINV-6` ground-unit lifecycle, occupancy, and amphibious embark/disembark
//! mutators on [`WorldState`] (`INV-3`, `INV-4`).

use scenario_schema::{HexId, TaskForceId, UnitId};

use crate::BPS_SCALE;
use crate::checkpoint::{
    ground_unit_tech_track, is_embark_diplomatically_compatible, resolve_active_entity_controller,
    validate_operational_command_node,
};
use crate::error::{SimError, SimErrorCode};
use crate::math::VeterancyXp;
use crate::state::WorldState;
use crate::types::{GroundUnitLocation, GroundUnitState};

impl WorldState {
    /// Spawns a new land-deployed primary ground unit while enforcing `CINV-6` occupancy,
    /// command-tree attachment, active strength, and refit-tier invariants.
    ///
    /// # Errors
    ///
    /// Fails closed with zero mutation on duplicate ID, unknown unit type/owner/command node,
    /// non-land or occupied destination, `NationalHighCommand` parent, or out-of-bounds fields.
    pub fn spawn_ground_unit(
        &mut self,
        unit_id: UnitId,
        state: GroundUnitState,
    ) -> Result<(), SimError> {
        if self.entities.ground_units.contains_key(&unit_id) {
            return Err(SimError::new(
                SimErrorCode::DuplicateEntity,
                "ground unit identifier already exists",
            ));
        }
        let tech_track = ground_unit_tech_track(&self.static_scenario, &state.unit_type_id)?;
        let controller =
            resolve_active_entity_controller(&self.diplomacy_weather, &state.owner_nation)?;
        validate_operational_command_node(
            &self.entities.command_nodes,
            &state.command_node_id,
            &controller,
        )?;
        if state.strength_bps == 0 || state.strength_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active ground unit strength_bps must be in 1..=BPS_SCALE",
            ));
        }
        self.static_scenario
            .validate_refit_tier(tech_track, state.refit_tier)?;

        let target_hex = match state.location {
            GroundUnitLocation::LandHex { hex } => hex,
            GroundUnitLocation::Embarked { .. } => {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "spawn_ground_unit requires GroundUnitLocation::LandHex",
                ));
            }
        };
        if !self
            .static_scenario
            .static_hex(target_hex)?
            .terrain
            .is_land()
        {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "ground unit must spawn on a land hex",
            ));
        }
        if self.ground_unit_at(target_hex).is_some() {
            return Err(SimError::new(
                SimErrorCode::HexOccupied,
                "destination land hex is already occupied by a primary ground unit",
            ));
        }

        self.spatial_index.insert_land_ground_unit(
            &self.static_scenario,
            &self.entities,
            &unit_id,
            target_hex,
            &state.command_node_id,
        )?;
        self.entities.ground_units.insert(unit_id, state);
        Ok(())
    }

    /// Moves a land-deployed ground unit to `dest_hex` (permitting `dest_hex == current_hex`) and
    /// updates its remaining movement points and `has_acted` flag atomically.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`],
    /// [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::HexOccupied`] without mutating state.
    pub fn move_ground_unit(
        &mut self,
        unit_id: &UnitId,
        dest_hex: HexId,
        remaining_mp: u8,
        has_acted: bool,
    ) -> Result<(), SimError> {
        let unit = self.entities.ground_units.get(unit_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
        })?;
        let old_hex = match unit.location {
            GroundUnitLocation::LandHex { hex } => hex,
            GroundUnitLocation::Embarked { .. } => {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "embarked ground unit cannot execute land movement",
                ));
            }
        };
        if !self.static_scenario.static_hex(dest_hex)?.terrain.is_land() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "ground unit cannot move onto a sea hex",
            ));
        }
        if dest_hex != old_hex && self.ground_unit_at(dest_hex).is_some() {
            return Err(SimError::new(
                SimErrorCode::HexOccupied,
                "destination land hex is already occupied",
            ));
        }
        let command_node_id = unit.command_node_id.clone();

        self.spatial_index.move_land_ground_unit(
            &self.static_scenario,
            &self.entities,
            unit_id,
            old_hex,
            dest_hex,
            &command_node_id,
        )?;
        if let Some(unit_mut) = self.entities.ground_units.get_mut(unit_id) {
            unit_mut.location = GroundUnitLocation::LandHex { hex: dest_hex };
            unit_mut.movement_points_remaining = remaining_mp;
            unit_mut.has_acted = has_acted;
        }
        Ok(())
    }

    /// Updates a ground unit's `movement_points_remaining` and `has_acted` unconditionally.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `unit_id` does not exist.
    pub fn set_ground_unit_mp_and_acted(
        &mut self,
        unit_id: &UnitId,
        movement_points_remaining: u8,
        has_acted: bool,
    ) -> Result<(), SimError> {
        let unit = self.entities.ground_units.get_mut(unit_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
        })?;
        unit.movement_points_remaining = movement_points_remaining;
        unit.has_acted = has_acted;
        Ok(())
    }

    /// Embarks a land-deployed ground unit onto `task_force_id`, validating diplomatic friendly
    /// access and amphibious lift capacity, recycling its `UnitSlot`, and dropping map links while
    /// retaining `field_hq_subordinates`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::BelligerentRequired`], or
    /// [`SimErrorCode::InvalidStateTransition`] without mutating state.
    pub fn embark_ground_unit(
        &mut self,
        unit_id: &UnitId,
        task_force_id: &TaskForceId,
    ) -> Result<(), SimError> {
        let unit = self.entities.ground_units.get(unit_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
        })?;
        let old_hex = match unit.location {
            GroundUnitLocation::LandHex { hex } => hex,
            GroundUnitLocation::Embarked { .. } => {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "ground unit is already embarked",
                ));
            }
        };
        let task_force = self
            .entities
            .task_forces
            .get(task_force_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
            })?;

        if !is_embark_diplomatically_compatible(
            &self.diplomacy_weather,
            &unit.owner_nation,
            &task_force.owner_nation,
        )? {
            return Err(SimError::new(
                SimErrorCode::BelligerentRequired,
                "ground unit lacks friendly diplomatic access to embark on task force",
            ));
        }

        let mut total_amphibious_capacity: u32 = 0;
        for ship_record in task_force.ships.values() {
            let ship_def = self
                .static_scenario
                .unit_types()
                .naval
                .get(&ship_record.unit_type_id)
                .ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::UnknownEntity,
                        "task force ship references unknown naval unit type",
                    )
                })?;
            total_amphibious_capacity =
                total_amphibious_capacity.saturating_add(u32::from(ship_def.amphibious_capacity));
        }
        let current_embarked =
            u32::try_from(task_force.embarked_ground_units.len()).map_err(|_| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "embarked ground unit count exceeded u32",
                )
            })?;
        if current_embarked >= total_amphibious_capacity {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "task force amphibious lift capacity is exhausted",
            ));
        }

        let command_node_id = unit.command_node_id.clone();
        self.spatial_index.embark_ground_unit(
            &self.static_scenario,
            &self.entities,
            unit_id,
            old_hex,
            &command_node_id,
        )?;
        if let Some(unit_mut) = self.entities.ground_units.get_mut(unit_id) {
            unit_mut.location = GroundUnitLocation::Embarked {
                task_force_id: task_force_id.clone(),
            };
        }
        if let Some(task_force_mut) = self.entities.task_forces.get_mut(task_force_id) {
            task_force_mut.embarked_ground_units.insert(unit_id.clone());
        }
        Ok(())
    }

    /// Disembarks an embarked ground unit onto an unoccupied land `dest_hex`, setting
    /// `movement_points_remaining = 0` and `has_acted = true`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`],
    /// [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::HexOccupied`] without mutating state.
    pub fn disembark_ground_unit(
        &mut self,
        unit_id: &UnitId,
        dest_hex: HexId,
    ) -> Result<(), SimError> {
        let unit = self.entities.ground_units.get(unit_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
        })?;
        let task_force_id = match &unit.location {
            GroundUnitLocation::Embarked { task_force_id } => task_force_id.clone(),
            GroundUnitLocation::LandHex { .. } => {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "land-deployed ground unit is not embarked",
                ));
            }
        };
        if !self.entities.task_forces.contains_key(&task_force_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "carrying task force does not exist",
            ));
        }
        if !self.static_scenario.static_hex(dest_hex)?.terrain.is_land() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "ground unit cannot disembark onto a sea hex",
            ));
        }
        if self.ground_unit_at(dest_hex).is_some() {
            return Err(SimError::new(
                SimErrorCode::HexOccupied,
                "disembark destination land hex is already occupied",
            ));
        }
        let command_node_id = unit.command_node_id.clone();

        self.spatial_index.disembark_ground_unit(
            &self.static_scenario,
            &self.entities,
            unit_id,
            dest_hex,
            &command_node_id,
        )?;
        if let Some(task_force_mut) = self.entities.task_forces.get_mut(&task_force_id) {
            task_force_mut.embarked_ground_units.remove(unit_id);
        }
        if let Some(unit_mut) = self.entities.ground_units.get_mut(unit_id) {
            unit_mut.location = GroundUnitLocation::LandHex { hex: dest_hex };
            unit_mut.movement_points_remaining = 0;
            unit_mut.has_acted = true;
        }
        Ok(())
    }

    /// Sets entrenchment and `has_acted` on a land-deployed ground unit.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::InvalidStateTransition`] if the
    /// unit does not exist or is currently embarked.
    pub fn entrench_ground_unit(
        &mut self,
        unit_id: &UnitId,
        entrenchment: u8,
        has_acted: bool,
    ) -> Result<(), SimError> {
        let unit = self.entities.ground_units.get_mut(unit_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
        })?;
        if matches!(unit.location, GroundUnitLocation::Embarked { .. }) {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "embarked ground unit cannot entrench",
            ));
        }
        unit.entrenchment = entrenchment;
        unit.has_acted = has_acted;
        Ok(())
    }

    /// Updates a ground unit's active `strength_bps` (`1..=BPS_SCALE`), `veterancy`, and optional
    /// `refit_tier` / `mark_acted` (`None` leaves the existing value unchanged).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] without mutating
    /// state.
    pub fn set_ground_unit_strength_and_xp(
        &mut self,
        unit_id: &UnitId,
        strength_bps: u16,
        veterancy: VeterancyXp,
        refit_tier: Option<u8>,
        mark_acted: Option<bool>,
    ) -> Result<(), SimError> {
        let unit = self.entities.ground_units.get(unit_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
        })?;
        if strength_bps == 0 || strength_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active ground unit strength_bps must be in 1..=BPS_SCALE",
            ));
        }
        if let Some(tier) = refit_tier {
            let tech_track = ground_unit_tech_track(&self.static_scenario, &unit.unit_type_id)?;
            self.static_scenario.validate_refit_tier(tech_track, tier)?;
        }

        if let Some(unit_mut) = self.entities.ground_units.get_mut(unit_id) {
            unit_mut.strength_bps = strength_bps;
            unit_mut.veterancy = veterancy;
            if let Some(tier) = refit_tier {
                unit_mut.refit_tier = tier;
            }
            if let Some(acted) = mark_acted {
                unit_mut.has_acted = acted;
            }
        }
        Ok(())
    }

    /// Destroys a land-deployed or embarked ground unit, updating occupancy/chunks, carrying task
    /// force embarkation sets, and `field_hq_subordinates` atomically.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `unit_id` does not exist.
    pub fn destroy_ground_unit(&mut self, unit_id: &UnitId) -> Result<(), SimError> {
        let unit = self.entities.ground_units.get(unit_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
        })?;
        let location = unit.location.clone();
        let command_node_id = unit.command_node_id.clone();

        if let GroundUnitLocation::Embarked { ref task_force_id } = location
            && !self.entities.task_forces.contains_key(task_force_id)
        {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "carrying task force does not exist",
            ));
        }

        self.spatial_index.remove_ground_unit(
            &self.static_scenario,
            &self.entities,
            unit_id,
            &location,
            &command_node_id,
        )?;
        if let GroundUnitLocation::Embarked { ref task_force_id } = location
            && let Some(task_force_mut) = self.entities.task_forces.get_mut(task_force_id)
        {
            task_force_mut.embarked_ground_units.remove(unit_id);
        }
        self.entities.ground_units.remove(unit_id);
        Ok(())
    }
}
