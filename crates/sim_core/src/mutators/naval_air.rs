//! Forward-only `CINV-6` port-ship, task-force, air-wing, and fixed-attachment mutators on
//! [`WorldState`] enforcing global ship conservation, amphibious casualty cleanup, and
//! `combat_support` pruning (`INV-3`, `INV-4`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingId, AttachmentId, CommandNodeId, HexCoord, HexId, MajorPowerId, NationId, ShipId,
    TaskForceId, UnitId,
};

use crate::BPS_SCALE;
use crate::checkpoint::{
    air_unit_tech_track, naval_unit_tech_track, resolve_active_entity_controller,
    validate_operational_command_node,
};
use crate::diplomacy::{DiplomaticStatusView, can_share_friendly_access};
use crate::error::{SimError, SimErrorCode};
use crate::math::VeterancyXp;
use crate::mutators::{
    prune_air_wing_from_combat_support, prune_task_force_from_combat_support,
    ship_id_exists_globally, task_force_amphibious_capacity,
};
use crate::state::WorldState;
use crate::static_scenario::hex_distance;
use crate::types::{
    ActiveAirDirective, AirWingState, ConvoyMissionAssignment, FixedAttachmentState,
    GroundUnitLocation, PortShipState, ShipRecord, TaskForceState,
};

/// Excess embarked ground units scheduled for destruction during a task-force sinking.
struct TaskForceSinkingPlan {
    remaining_ship_count: usize,
    units_to_destroy: Vec<(UnitId, GroundUnitLocation, CommandNodeId)>,
}

impl WorldState {
    /// Validates candidate assembly ships for uniqueness, custody, and port adjacency, returning slowest speed.
    fn validate_task_force_assembly_ships(
        &self,
        task_force_controller: &MajorPowerId,
        sea_coordinate: HexCoord,
        ship_ids: &[ShipId],
    ) -> Result<u8, SimError> {
        let mut unique_ship_ids: BTreeSet<&ShipId> = BTreeSet::new();
        let mut minimum_speed: u8 = u8::MAX;
        for ship_id in ship_ids {
            if !unique_ship_ids.insert(ship_id) {
                return Err(SimError::new(
                    SimErrorCode::DuplicateEntity,
                    "duplicate ship_id passed to assemble_task_force",
                ));
            }
            let port_ship = self.entities.port_ships.get(ship_id).ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "port ship does not exist")
            })?;
            let ship_controller =
                resolve_active_entity_controller(&self.diplomacy_weather, &port_ship.owner_nation)?;
            if &ship_controller != task_force_controller {
                return Err(SimError::new(
                    SimErrorCode::ShipConservationViolation,
                    "assembled ship must share controlling major power with task force",
                ));
            }
            let port_coordinate = self.static_scenario.hex_coord(port_ship.port_hex)?;
            if hex_distance(port_coordinate, sea_coordinate) != 1 {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "assembled port ship is not adjacent to target sea_hex",
                ));
            }
            let effective_stats = self
                .static_scenario
                .effective_naval_stats(&port_ship.unit_type_id, port_ship.refit_tier)?;
            minimum_speed = minimum_speed.min(effective_stats.speed_knots);
        }
        Ok(minimum_speed)
    }

    /// Validates port terrain, adjacency, diplomatic access, and ship conservation for disbanding a task force.
    fn validate_task_force_disband_target(
        &self,
        task_force: &TaskForceState,
        port_hex: HexId,
    ) -> Result<(), SimError> {
        if !task_force.embarked_ground_units.is_empty() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot disband a task force carrying embarked ground units",
            ));
        }
        let port_static = self.static_scenario.static_hex(port_hex)?;
        if !port_static.terrain.is_land() || port_static.port_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "disband destination must be a land hex with port_level > 0",
            ));
        }
        let port_coordinate = self.static_scenario.hex_coord(port_hex)?;
        let sea_coordinate = self.static_scenario.hex_coord(task_force.sea_hex)?;
        if hex_distance(port_coordinate, sea_coordinate) != 1 {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "disband port hex must be adjacent to task force sea_hex",
            ));
        }
        let port_owner_slot = self.hex_dynamic(port_hex)?.owner.ok_or_else(|| {
            SimError::new(
                SimErrorCode::InvalidStateTransition,
                "disband port hex must be owned",
            )
        })?;
        let port_owner = self.static_scenario.nation_for_slot(port_owner_slot)?;
        let task_force_controller =
            resolve_active_entity_controller(&self.diplomacy_weather, &task_force.owner_nation)?;
        let task_force_owner_status = self
            .diplomacy_weather
            .nation_diplomatic_status(&task_force.owner_nation)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "task force owner nation does not exist",
                )
            })?;
        let port_owner_status = self
            .diplomacy_weather
            .nation_diplomatic_status(port_owner)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "disband port owner nation does not exist",
                )
            })?;
        let is_same_controlling_power = matches!(port_owner, NationId::Major { id } if id == &task_force_controller)
            || port_owner_status.controlling_major_power.as_ref() == Some(&task_force_controller);
        let has_friendly_access = task_force_owner_status.spawned
            && !task_force_owner_status.capitulated
            && (is_same_controlling_power || task_force_owner_status.belligerent)
            && can_share_friendly_access(
                &self.diplomacy_weather,
                &task_force_controller,
                port_owner,
            )?;
        if !has_friendly_access {
            return Err(SimError::new(
                SimErrorCode::BelligerentRequired,
                "task force lacks friendly diplomatic access to disband at target port",
            ));
        }
        for ship_id in task_force.ships.keys() {
            if self.entities.port_ships.contains_key(ship_id) {
                return Err(SimError::new(
                    SimErrorCode::ShipConservationViolation,
                    "ship conservation conflict when returning ship to port",
                ));
            }
        }
        Ok(())
    }

    /// Pre-validates sunk ships, coordinates, and descending-order excess embarked units to destroy.
    fn collect_excess_embarked_units(
        &self,
        task_force: &TaskForceState,
        sunk_ship_ids: &BTreeSet<ShipId>,
    ) -> Result<TaskForceSinkingPlan, SimError> {
        if sunk_ship_ids.is_empty() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "sunk_ship_ids must not be empty",
            ));
        }
        for ship_id in sunk_ship_ids {
            if !task_force.ships.contains_key(ship_id) {
                return Err(SimError::new(
                    SimErrorCode::UnknownEntity,
                    "sunk ship does not belong to specified task force",
                ));
            }
        }
        let _ = self.static_scenario.hex_coord(task_force.sea_hex)?;

        let remaining_ship_count = task_force.ships.len() - sunk_ship_ids.len();
        let remaining_capacity = task_force_amphibious_capacity(
            &self.static_scenario,
            &task_force.ships,
            Some(sunk_ship_ids),
        )?;
        let embarked_count = task_force.embarked_ground_units.len();
        let excess_count = if remaining_ship_count == 0 {
            embarked_count
        } else {
            let remaining_capacity_usize =
                usize::try_from(remaining_capacity).unwrap_or(usize::MAX);
            embarked_count.saturating_sub(remaining_capacity_usize)
        };

        let mut units_to_destroy: Vec<(UnitId, GroundUnitLocation, CommandNodeId)> =
            Vec::with_capacity(excess_count);
        for unit_id in task_force
            .embarked_ground_units
            .iter()
            .rev()
            .take(excess_count)
        {
            let unit = self.entities.ground_units.get(unit_id).ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "embarked ground unit missing from ground_units table",
                )
            })?;
            if let GroundUnitLocation::LandHex { hex } = unit.location {
                let _ = self.static_scenario.hex_coord(hex)?;
                let _ = usize::try_from(hex.0).map_err(|_| {
                    SimError::new(SimErrorCode::OutOfBounds, "hex identifier out of bounds")
                })?;
            }
            units_to_destroy.push((
                unit_id.clone(),
                unit.location.clone(),
                unit.command_node_id.clone(),
            ));
        }

        Ok(TaskForceSinkingPlan {
            remaining_ship_count,
            units_to_destroy,
        })
    }

    /// Adds a newly constructed or mobilized ship into a land port while enforcing global ship
    /// conservation across `port_ships` and `task_forces[*].ships`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::DuplicateEntity`], [`SimErrorCode::ShipConservationViolation`],
    /// [`SimErrorCode::UnknownEntity`], [`SimErrorCode::CommandTreeViolation`],
    /// [`SimErrorCode::InvalidTerrain`], or [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn add_port_ship(&mut self, ship_id: ShipId, ship: PortShipState) -> Result<(), SimError> {
        if self.entities.port_ships.contains_key(&ship_id) {
            return Err(SimError::new(
                SimErrorCode::DuplicateEntity,
                "port ship identifier already exists",
            ));
        }
        if ship_id_exists_globally(&self.entities, &ship_id) {
            return Err(SimError::new(
                SimErrorCode::ShipConservationViolation,
                "ship identifier already exists inside an active task force",
            ));
        }
        let tech_track = naval_unit_tech_track(&self.static_scenario, &ship.unit_type_id)?;
        let controller =
            resolve_active_entity_controller(&self.diplomacy_weather, &ship.owner_nation)?;
        validate_operational_command_node(
            &self.entities.command_nodes,
            &ship.command_node_id,
            &controller,
        )?;
        let port_static = self.static_scenario.static_hex(ship.port_hex)?;
        if !port_static.terrain.is_land() || port_static.port_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "port ship requires a land hex with port_level > 0",
            ));
        }
        if ship.hp_bps == 0 || ship.hp_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active port ship hp_bps must be in 1..=BPS_SCALE",
            ));
        }
        self.static_scenario
            .validate_refit_tier(tech_track, ship.refit_tier)?;

        self.spatial_index.insert_port_ship(
            &self.static_scenario,
            &self.entities,
            &ship_id,
            ship.port_hex,
            &ship.command_node_id,
        )?;
        self.entities.port_ships.insert(ship_id, ship);
        Ok(())
    }

    /// Relocates a port ship to another land port hex and updates its spatial index entry.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::OutOfBounds`], or
    /// [`SimErrorCode::InvalidTerrain`] with zero mutation.
    pub fn relocate_port_ship(
        &mut self,
        ship_id: &ShipId,
        dest_port_hex: HexId,
    ) -> Result<(), SimError> {
        let ship = self.entities.port_ships.get(ship_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "port ship does not exist")
        })?;
        let destination_static = self.static_scenario.static_hex(dest_port_hex)?;
        if !destination_static.terrain.is_land() || destination_static.port_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "destination hex for port ship must be a land port hex",
            ));
        }
        let previous_hex = ship.port_hex;
        let command_node_id = ship.command_node_id.clone();

        self.spatial_index.relocate_port_ship(
            &self.static_scenario,
            &self.entities,
            ship_id,
            previous_hex,
            dest_port_hex,
            &command_node_id,
        )?;
        if let Some(ship_mut) = self.entities.port_ships.get_mut(ship_id) {
            ship_mut.port_hex = dest_port_hex;
        }
        Ok(())
    }

    /// Updates a port ship's active `hp_bps` (`1..=BPS_SCALE`), `veterancy`, and optional
    /// `refit_tier` (`None` leaves existing `refit_tier` unchanged).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn set_port_ship_hp_and_xp(
        &mut self,
        ship_id: &ShipId,
        hp_bps: u16,
        veterancy: VeterancyXp,
        refit_tier: Option<u8>,
    ) -> Result<(), SimError> {
        let ship = self.entities.port_ships.get(ship_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "port ship does not exist")
        })?;
        if hp_bps == 0 || hp_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active port ship hp_bps must be in 1..=BPS_SCALE",
            ));
        }
        if let Some(tier) = refit_tier {
            let tech_track = naval_unit_tech_track(&self.static_scenario, &ship.unit_type_id)?;
            self.static_scenario.validate_refit_tier(tech_track, tier)?;
        }

        if let Some(ship_mut) = self.entities.port_ships.get_mut(ship_id) {
            ship_mut.hp_bps = hp_bps;
            ship_mut.veterancy = veterancy;
            if let Some(tier) = refit_tier {
                ship_mut.refit_tier = tier;
            }
        }
        Ok(())
    }

    /// Removes and returns a port ship, clearing its spatial chunk, subordinate, and link entries.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `ship_id` does not exist.
    pub fn remove_port_ship(&mut self, ship_id: &ShipId) -> Result<PortShipState, SimError> {
        let ship = self.entities.port_ships.get(ship_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "port ship does not exist")
        })?;
        let port_hex = ship.port_hex;
        let command_node_id = ship.command_node_id.clone();

        self.spatial_index.remove_port_ship(
            &self.static_scenario,
            &self.entities,
            ship_id,
            port_hex,
            &command_node_id,
        )?;
        self.entities
            .port_ships
            .remove(ship_id)
            .ok_or_else(|| SimError::new(SimErrorCode::UnknownEntity, "port ship does not exist"))
    }

    /// Atomically moves `ship_ids` out of adjacent ports into a new sea [`TaskForceState`],
    /// preserving each ship's original `owner_nation` under same-controlling-power custody and
    /// seeding `movement_points_remaining` to the slowest ship's effective speed.
    ///
    /// # Errors
    ///
    /// Fails closed with zero mutation on empty/duplicate `ship_ids`, non-sea or non-adjacent
    /// `sea_hex`, invalid owner/command node, or cross-power ship custody mismatch.
    pub fn assemble_task_force(
        &mut self,
        task_force_id: TaskForceId,
        owner_nation: NationId,
        command_node_id: CommandNodeId,
        sea_hex: HexId,
        ship_ids: &[ShipId],
    ) -> Result<(), SimError> {
        if self.entities.task_forces.contains_key(&task_force_id) {
            return Err(SimError::new(
                SimErrorCode::DuplicateEntity,
                "task force identifier already exists",
            ));
        }
        if ship_ids.is_empty() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "task force assembly requires at least one ship",
            ));
        }
        let task_force_controller =
            resolve_active_entity_controller(&self.diplomacy_weather, &owner_nation)?;
        validate_operational_command_node(
            &self.entities.command_nodes,
            &command_node_id,
            &task_force_controller,
        )?;
        if !self.static_scenario.static_hex(sea_hex)?.terrain.is_sea() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "task force must assemble on a sea hex",
            ));
        }
        let sea_coordinate = self.static_scenario.hex_coord(sea_hex)?;
        let minimum_speed = self.validate_task_force_assembly_ships(
            &task_force_controller,
            sea_coordinate,
            ship_ids,
        )?;

        let mut assembled_ships: BTreeMap<ShipId, ShipRecord> = BTreeMap::new();
        for ship_id in ship_ids {
            let removed_ship = self.remove_port_ship(ship_id)?;
            assembled_ships.insert(
                ship_id.clone(),
                ShipRecord {
                    unit_type_id: removed_ship.unit_type_id,
                    owner_nation: removed_ship.owner_nation,
                    hp_bps: removed_ship.hp_bps,
                    veterancy: removed_ship.veterancy,
                    refit_tier: removed_ship.refit_tier,
                },
            );
        }

        self.spatial_index.insert_task_force(
            &self.static_scenario,
            &self.entities,
            &task_force_id,
            sea_hex,
            &command_node_id,
        )?;
        self.entities.task_forces.insert(
            task_force_id,
            TaskForceState {
                owner_nation,
                command_node_id,
                sea_hex,
                ships: assembled_ships,
                embarked_ground_units: BTreeSet::new(),
                convoy_mission: None,
                movement_points_remaining: minimum_speed,
                has_acted: false,
            },
        );
        Ok(())
    }

    /// Moves a task force to a sea hex and updates `movement_points_remaining` and `has_acted`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::OutOfBounds`], or
    /// [`SimErrorCode::InvalidTerrain`] with zero mutation.
    pub fn move_task_force(
        &mut self,
        task_force_id: &TaskForceId,
        dest_sea_hex: HexId,
        remaining_mp: u8,
        has_acted: bool,
    ) -> Result<(), SimError> {
        let task_force = self
            .entities
            .task_forces
            .get(task_force_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
            })?;
        if !self
            .static_scenario
            .static_hex(dest_sea_hex)?
            .terrain
            .is_sea()
        {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "task force destination must be a sea hex",
            ));
        }
        let previous_hex = task_force.sea_hex;
        let command_node_id = task_force.command_node_id.clone();

        self.spatial_index.move_task_force(
            &self.static_scenario,
            &self.entities,
            task_force_id,
            previous_hex,
            dest_sea_hex,
            &command_node_id,
        )?;
        if let Some(task_force_mut) = self.entities.task_forces.get_mut(task_force_id) {
            task_force_mut.sea_hex = dest_sea_hex;
            task_force_mut.movement_points_remaining = remaining_mp;
            task_force_mut.has_acted = has_acted;
        }
        Ok(())
    }

    /// Sets `movement_points_remaining` and `has_acted` on a task force unconditionally.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `task_force_id` does not exist.
    pub fn set_task_force_mp_and_acted(
        &mut self,
        task_force_id: &TaskForceId,
        movement_points_remaining: u8,
        has_acted: bool,
    ) -> Result<(), SimError> {
        let task_force = self
            .entities
            .task_forces
            .get_mut(task_force_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
            })?;
        task_force.movement_points_remaining = movement_points_remaining;
        task_force.has_acted = has_acted;
        Ok(())
    }

    /// Updates a ship's active `hp_bps` (`1..=BPS_SCALE`), `veterancy`, and optional `refit_tier`
    /// inside an active task force.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn set_task_force_ship_hp_and_xp(
        &mut self,
        task_force_id: &TaskForceId,
        ship_id: &ShipId,
        hp_bps: u16,
        veterancy: VeterancyXp,
        refit_tier: Option<u8>,
    ) -> Result<(), SimError> {
        let task_force = self
            .entities
            .task_forces
            .get(task_force_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
            })?;
        let ship = task_force.ships.get(ship_id).ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "ship does not belong to specified task force",
            )
        })?;
        if hp_bps == 0 || hp_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active task force ship hp_bps must be in 1..=BPS_SCALE",
            ));
        }
        if let Some(tier) = refit_tier {
            let tech_track = naval_unit_tech_track(&self.static_scenario, &ship.unit_type_id)?;
            self.static_scenario.validate_refit_tier(tech_track, tier)?;
        }

        if let Some(task_force_mut) = self.entities.task_forces.get_mut(task_force_id)
            && let Some(ship_mut) = task_force_mut.ships.get_mut(ship_id)
        {
            ship_mut.hp_bps = hp_bps;
            ship_mut.veterancy = veterancy;
            if let Some(tier) = refit_tier {
                ship_mut.refit_tier = tier;
            }
        }
        Ok(())
    }

    /// Atomically disbands a task force into an adjacent friendly-accessible land port, returning
    /// every ship with its original `owner_nation` and pruning `combat_support`.
    ///
    /// # Errors
    ///
    /// Fails closed with zero mutation if embarked ground units remain, `port_hex` is not an
    /// adjacent land port, or the port is unowned / lacks friendly access.
    pub fn disband_task_force(
        &mut self,
        task_force_id: &TaskForceId,
        port_hex: HexId,
    ) -> Result<(), SimError> {
        let task_force = self
            .entities
            .task_forces
            .get(task_force_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
            })?;
        self.validate_task_force_disband_target(task_force, port_hex)?;

        let sea_hex = task_force.sea_hex;
        let command_node_id = task_force.command_node_id.clone();
        self.spatial_index.remove_task_force(
            &self.static_scenario,
            &self.entities,
            task_force_id,
            sea_hex,
            &command_node_id,
        )?;
        let removed_task_force =
            self.entities
                .task_forces
                .remove(task_force_id)
                .ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
                })?;
        for (ship_id, ship_record) in removed_task_force.ships {
            self.spatial_index.insert_port_ship(
                &self.static_scenario,
                &self.entities,
                &ship_id,
                port_hex,
                &removed_task_force.command_node_id,
            )?;
            self.entities.port_ships.insert(
                ship_id,
                PortShipState {
                    unit_type_id: ship_record.unit_type_id,
                    owner_nation: ship_record.owner_nation,
                    command_node_id: removed_task_force.command_node_id.clone(),
                    port_hex,
                    hp_bps: ship_record.hp_bps,
                    veterancy: ship_record.veterancy,
                    refit_tier: ship_record.refit_tier,
                },
            );
        }
        prune_task_force_from_combat_support(&mut self.turn_meta, task_force_id);
        Ok(())
    }

    /// Atomically sinks `sunk_ship_ids` in `task_force_id`, destroying excess (or all, when zero
    /// ships remain) embarked ground units in descending [`UnitId`] order, purging destroyed units
    /// from `field_hq_subordinates`, removing an empty task force, pruning `combat_support`, and
    /// returning the destroyed [`UnitId`]s in descending order.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::OutOfBounds`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation if `task_force_id` or any ship
    /// is unknown or `sunk_ship_ids` is empty.
    pub fn sink_ships_in_task_force(
        &mut self,
        task_force_id: &TaskForceId,
        sunk_ship_ids: &BTreeSet<ShipId>,
    ) -> Result<Vec<UnitId>, SimError> {
        let task_force = self
            .entities
            .task_forces
            .get(task_force_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
            })?;
        let sinking_plan = self.collect_excess_embarked_units(task_force, sunk_ship_ids)?;
        let sea_hex = task_force.sea_hex;
        let task_force_command_node_id = task_force.command_node_id.clone();

        let mut destroyed_unit_ids: Vec<UnitId> =
            Vec::with_capacity(sinking_plan.units_to_destroy.len());
        for (unit_id, location, unit_command_node_id) in sinking_plan.units_to_destroy {
            self.spatial_index.remove_ground_unit(
                &self.static_scenario,
                &self.entities,
                &unit_id,
                &location,
                &unit_command_node_id,
            )?;
            self.entities.ground_units.remove(&unit_id);
            destroyed_unit_ids.push(unit_id);
        }

        if sinking_plan.remaining_ship_count == 0 {
            self.spatial_index.remove_task_force(
                &self.static_scenario,
                &self.entities,
                task_force_id,
                sea_hex,
                &task_force_command_node_id,
            )?;
            self.entities.task_forces.remove(task_force_id);
            prune_task_force_from_combat_support(&mut self.turn_meta, task_force_id);
        } else if let Some(task_force_mut) = self.entities.task_forces.get_mut(task_force_id) {
            for ship_id in sunk_ship_ids {
                task_force_mut.ships.remove(ship_id);
            }
            for unit_id in &destroyed_unit_ids {
                task_force_mut.embarked_ground_units.remove(unit_id);
            }
        }

        Ok(destroyed_unit_ids)
    }

    /// Atomically destroys a task force, all of its ships, and all embarked ground units (returned
    /// in descending [`UnitId`] order), purging `field_hq_subordinates` and `combat_support`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `task_force_id` does not exist.
    pub fn destroy_task_force(
        &mut self,
        task_force_id: &TaskForceId,
    ) -> Result<Vec<UnitId>, SimError> {
        let all_ship_ids: BTreeSet<ShipId> = self
            .entities
            .task_forces
            .get(task_force_id)
            .ok_or_else(|| SimError::new(SimErrorCode::UnknownEntity, "task force does not exist"))?
            .ships
            .keys()
            .cloned()
            .collect();
        self.sink_ships_in_task_force(task_force_id, &all_ship_ids)
    }

    /// Assigns or clears (`None`) a convoy escort/raid mission on a task force.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] if `task_force_id` or `mission.route_id` is unknown.
    pub fn set_task_force_convoy_mission(
        &mut self,
        task_force_id: &TaskForceId,
        mission: Option<ConvoyMissionAssignment>,
    ) -> Result<(), SimError> {
        if !self.entities.task_forces.contains_key(task_force_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "task force does not exist",
            ));
        }
        if let Some(ref assignment) = mission
            && !self
                .static_scenario
                .convoy_routes()
                .contains_key(&assignment.route_id)
        {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "convoy mission references unknown convoy route",
            ));
        }
        if let Some(task_force_mut) = self.entities.task_forces.get_mut(task_force_id) {
            task_force_mut.convoy_mission = mission;
        }
        Ok(())
    }

    /// Adds a new air wing onto a land airfield hex.
    ///
    /// # Errors
    ///
    /// Fails closed with zero mutation on duplicate ID, unknown type/owner/command node,
    /// non-airfield hex, out-of-bounds strength/tier, or out-of-bounds directive `target_hex`.
    pub fn add_air_wing(
        &mut self,
        air_wing_id: AirWingId,
        state: AirWingState,
    ) -> Result<(), SimError> {
        if self.entities.air_wings.contains_key(&air_wing_id) {
            return Err(SimError::new(
                SimErrorCode::DuplicateEntity,
                "air wing identifier already exists",
            ));
        }
        let tech_track = air_unit_tech_track(&self.static_scenario, &state.unit_type_id)?;
        let controller =
            resolve_active_entity_controller(&self.diplomacy_weather, &state.owner_nation)?;
        validate_operational_command_node(
            &self.entities.command_nodes,
            &state.command_node_id,
            &controller,
        )?;
        let airfield_static = self.static_scenario.static_hex(state.airfield_hex)?;
        if !airfield_static.terrain.is_land() || airfield_static.airfield_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "air wing requires a land hex with airfield_level > 0",
            ));
        }
        if state.strength_bps == 0 || state.strength_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active air wing strength_bps must be in 1..=BPS_SCALE",
            ));
        }
        self.static_scenario
            .validate_refit_tier(tech_track, state.refit_tier)?;
        if let Some(ref directive) = state.directive {
            let _ = self.static_scenario.static_hex(directive.target_hex)?;
        }

        self.spatial_index.insert_air_wing(
            &self.static_scenario,
            &self.entities,
            &air_wing_id,
            state.airfield_hex,
            &state.command_node_id,
        )?;
        self.entities.air_wings.insert(air_wing_id, state);
        Ok(())
    }

    /// Rebases an air wing to another land airfield hex and updates its `has_acted` flag.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::OutOfBounds`], or
    /// [`SimErrorCode::InvalidTerrain`] with zero mutation.
    pub fn rebase_air_wing(
        &mut self,
        air_wing_id: &AirWingId,
        dest_airfield_hex: HexId,
        has_acted: bool,
    ) -> Result<(), SimError> {
        let air_wing =
            self.entities.air_wings.get(air_wing_id).ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "air wing does not exist")
            })?;
        let destination_static = self.static_scenario.static_hex(dest_airfield_hex)?;
        if !destination_static.terrain.is_land() || destination_static.airfield_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "rebase destination must be a land hex with airfield_level > 0",
            ));
        }
        let previous_hex = air_wing.airfield_hex;
        let command_node_id = air_wing.command_node_id.clone();

        self.spatial_index.rebase_air_wing(
            &self.static_scenario,
            &self.entities,
            air_wing_id,
            previous_hex,
            dest_airfield_hex,
            &command_node_id,
        )?;
        if let Some(air_wing_mut) = self.entities.air_wings.get_mut(air_wing_id) {
            air_wing_mut.airfield_hex = dest_airfield_hex;
            air_wing_mut.has_acted = has_acted;
        }
        Ok(())
    }

    /// Assigns or clears (`None`) an active air directive on an air wing and sets `has_acted`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn set_air_wing_directive(
        &mut self,
        air_wing_id: &AirWingId,
        directive: Option<ActiveAirDirective>,
        has_acted: bool,
    ) -> Result<(), SimError> {
        if !self.entities.air_wings.contains_key(air_wing_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "air wing does not exist",
            ));
        }
        if let Some(ref active_directive) = directive {
            let _ = self
                .static_scenario
                .static_hex(active_directive.target_hex)?;
        }
        if let Some(air_wing_mut) = self.entities.air_wings.get_mut(air_wing_id) {
            air_wing_mut.directive = directive;
            air_wing_mut.has_acted = has_acted;
        }
        Ok(())
    }

    /// Updates an air wing's active `strength_bps` (`1..=BPS_SCALE`), `veterancy`, and optional
    /// `refit_tier` / `mark_acted` (`None` leaves existing values unchanged).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] with zero mutation.
    pub fn set_air_wing_strength_and_xp(
        &mut self,
        air_wing_id: &AirWingId,
        strength_bps: u16,
        veterancy: VeterancyXp,
        refit_tier: Option<u8>,
        mark_acted: Option<bool>,
    ) -> Result<(), SimError> {
        let air_wing =
            self.entities.air_wings.get(air_wing_id).ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "air wing does not exist")
            })?;
        if strength_bps == 0 || strength_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active air wing strength_bps must be in 1..=BPS_SCALE",
            ));
        }
        if let Some(tier) = refit_tier {
            let tech_track = air_unit_tech_track(&self.static_scenario, &air_wing.unit_type_id)?;
            self.static_scenario.validate_refit_tier(tech_track, tier)?;
        }

        if let Some(air_wing_mut) = self.entities.air_wings.get_mut(air_wing_id) {
            air_wing_mut.strength_bps = strength_bps;
            air_wing_mut.veterancy = veterancy;
            if let Some(tier) = refit_tier {
                air_wing_mut.refit_tier = tier;
            }
            if let Some(acted) = mark_acted {
                air_wing_mut.has_acted = acted;
            }
        }
        Ok(())
    }

    /// Destroys an air wing, clearing spatial entries and pruning it from `combat_support`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `air_wing_id` does not exist.
    pub fn destroy_air_wing(&mut self, air_wing_id: &AirWingId) -> Result<(), SimError> {
        let air_wing =
            self.entities.air_wings.get(air_wing_id).ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "air wing does not exist")
            })?;
        let airfield_hex = air_wing.airfield_hex;
        let command_node_id = air_wing.command_node_id.clone();

        self.spatial_index.remove_air_wing(
            &self.static_scenario,
            &self.entities,
            air_wing_id,
            airfield_hex,
            &command_node_id,
        )?;
        self.entities.air_wings.remove(air_wing_id);
        prune_air_wing_from_combat_support(&mut self.turn_meta, air_wing_id);
        Ok(())
    }

    /// Adds a fixed coastal/fort/AA attachment on an owned land hex (requiring an adjacent sea hex
    /// when `coastal_battery > 0`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::DuplicateEntity`], [`SimErrorCode::UnknownEntity`],
    /// [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn add_fixed_attachment(
        &mut self,
        attachment: FixedAttachmentState,
    ) -> Result<(), SimError> {
        if self.entities.fixed_attachments.contains_key(&attachment.id) {
            return Err(SimError::new(
                SimErrorCode::DuplicateEntity,
                "fixed attachment identifier already exists",
            ));
        }
        if !self
            .diplomacy_weather
            .major_powers
            .contains_key(&attachment.owner_power)
        {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "fixed attachment owner_power does not exist",
            ));
        }
        if !self
            .static_scenario
            .static_hex(attachment.hex)?
            .terrain
            .is_land()
        {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "fixed attachment must be placed on a land hex",
            ));
        }
        if self.hex_dynamic(attachment.hex)?.owner.is_none() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "fixed attachment must be placed on an owned land hex",
            ));
        }
        if attachment.coastal_battery > 0
            && !self.static_scenario.has_sea_neighbor(attachment.hex)?
        {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "coastal battery attachment requires an adjacent sea hex",
            ));
        }

        self.spatial_index.insert_fixed_attachment(
            &self.static_scenario,
            &attachment.id,
            attachment.hex,
        )?;
        self.entities
            .fixed_attachments
            .insert(attachment.id.clone(), attachment);
        Ok(())
    }

    /// Removes and returns an existing fixed attachment.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] when `attachment_id` does not exist.
    pub fn remove_fixed_attachment(
        &mut self,
        attachment_id: &AttachmentId,
    ) -> Result<FixedAttachmentState, SimError> {
        let hex = self
            .entities
            .fixed_attachments
            .get(attachment_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "fixed attachment does not exist",
                )
            })?
            .hex;
        self.spatial_index
            .remove_fixed_attachment(&self.static_scenario, attachment_id, hex)?;
        self.entities
            .fixed_attachments
            .remove(attachment_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "fixed attachment does not exist",
                )
            })
    }
}
