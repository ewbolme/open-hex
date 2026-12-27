//! Forward-only `CINV-6` command-tree (`FieldHq`), `reassign_command`, and runtime minor-nation
//! alignment/spawning mutators (including deterministic `<= 64`-byte slug truncation and derived
//! `RoleTopology` refreshes) (`INV-2`, `INV-3`, `INV-4`).

use scenario_schema::{
    CommandNodeId, CommandNodeKind, HexId, MajorPowerId, MinorNationId, RoleArchetype,
    RoleBindingDef, RoleId, SideDef,
};

use crate::MAX_THEATERS_PER_POWER;
use crate::checkpoint::{
    build_role_topology, resolve_active_entity_controller, validate_operational_command_node,
};
use crate::dto::CommandableEntityRef;
use crate::error::{SimError, SimErrorCode};
use crate::state::WorldState;
use crate::types::CommandNodeState;

/// Maximum UTF-8 byte length permitted for canonical scenario/runtime identifier slugs.
const MAX_SLUG_BYTES: usize = 64;

/// Probes a deterministic `<= 64`-byte ASCII slug built from `prefix + truncated_base + suffix`,
/// starting with empty suffix `""` before `_2`, `_3`, ..., until `is_occupied` returns `false`.
fn probe_truncated_slug<T, Parse, IsOccupied>(
    prefix: &str,
    base: &str,
    parse: Parse,
    is_occupied: IsOccupied,
) -> Result<T, SimError>
where
    Parse: Fn(String) -> Result<T, SimError>,
    IsOccupied: Fn(&T) -> bool,
{
    let mut attempt: u32 = 1;
    loop {
        let suffix = if attempt == 1 {
            String::new()
        } else {
            format!("_{attempt}")
        };
        let available_base_len = MAX_SLUG_BYTES
            .checked_sub(prefix.len().saturating_add(suffix.len()))
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "truncated slug prefix and suffix exceeded 64-byte limit",
                )
            })?;
        let base_slice_len = base.len().min(available_base_len);
        let truncated_base = base.get(..base_slice_len).ok_or_else(|| {
            SimError::new(
                SimErrorCode::InvalidStateTransition,
                "minor nation slug must be pure ASCII for byte-prefix truncation",
            )
        })?;
        let candidate_id = parse(format!("{prefix}{truncated_base}{suffix}"))?;
        if !is_occupied(&candidate_id) {
            return Ok(candidate_id);
        }
        attempt = attempt.checked_add(1).ok_or_else(|| {
            SimError::new(
                SimErrorCode::IntegerOverflow,
                "truncated slug collision probe exhausted u32::MAX",
            )
        })?;
    }
}

impl WorldState {
    /// Adds a new on-map `FieldHq` parented under a same-power `TheaterBranchCommand` on an owned
    /// land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::DuplicateEntity`], [`SimErrorCode::UnknownEntity`],
    /// [`SimErrorCode::CommandTreeViolation`], [`SimErrorCode::OutOfBounds`],
    /// [`SimErrorCode::InvalidTerrain`], or [`SimErrorCode::InvalidStateTransition`] with zero
    /// mutation.
    pub fn add_field_hq(
        &mut self,
        node_id: CommandNodeId,
        major_power_id: MajorPowerId,
        parent_theater_id: CommandNodeId,
        hex: HexId,
    ) -> Result<(), SimError> {
        if self.entities.command_nodes.contains_key(&node_id) {
            return Err(SimError::new(
                SimErrorCode::DuplicateEntity,
                "command node identifier already exists",
            ));
        }
        if !self
            .diplomacy_weather
            .major_powers
            .contains_key(&major_power_id)
        {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "major power does not exist",
            ));
        }
        let parent_node = self
            .entities
            .command_nodes
            .get(&parent_theater_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "parent theater command node does not exist",
                )
            })?;
        if parent_node.major_power_id != major_power_id
            || !matches!(parent_node.kind, CommandNodeKind::TheaterBranchCommand)
        {
            return Err(SimError::new(
                SimErrorCode::CommandTreeViolation,
                "FieldHq parent must be a same-power TheaterBranchCommand",
            ));
        }
        if !self.static_scenario.static_hex(hex)?.terrain.is_land() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "FieldHq must be positioned on a land hex",
            ));
        }
        if self.hex_dynamic(hex)?.owner.is_none() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "FieldHq must be positioned on an owned land hex",
            ));
        }
        let coord = self.static_scenario.hex_coord(hex)?;

        self.spatial_index
            .insert_field_hq(&self.static_scenario, &node_id, coord)?;
        self.entities.command_nodes.insert(
            node_id,
            CommandNodeState {
                major_power_id,
                parent: Some(parent_theater_id),
                kind: CommandNodeKind::FieldHq { hex: coord },
            },
        );
        Ok(())
    }

    /// Moves an existing `FieldHq` to an owned land hex and re-rasterizes all directly attached
    /// on-map subordinate `command_links` atomically.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::CommandTreeViolation`],
    /// [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn move_field_hq(
        &mut self,
        node_id: &CommandNodeId,
        dest_hex: HexId,
    ) -> Result<(), SimError> {
        let node = self.entities.command_nodes.get(node_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "command node does not exist")
        })?;
        let old_coord = match node.kind {
            CommandNodeKind::FieldHq { hex } => hex,
            CommandNodeKind::NationalHighCommand | CommandNodeKind::TheaterBranchCommand => {
                return Err(SimError::new(
                    SimErrorCode::CommandTreeViolation,
                    "move_field_hq targets only FieldHq command nodes",
                ));
            }
        };
        if !self.static_scenario.static_hex(dest_hex)?.terrain.is_land() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "FieldHq destination must be a land hex",
            ));
        }
        if self.hex_dynamic(dest_hex)?.owner.is_none() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "FieldHq destination must be an owned land hex",
            ));
        }
        let new_coord = self.static_scenario.hex_coord(dest_hex)?;

        self.spatial_index.move_field_hq(
            &self.static_scenario,
            &self.entities,
            node_id,
            old_coord,
            new_coord,
        )?;
        if let Some(node_mut) = self.entities.command_nodes.get_mut(node_id) {
            node_mut.kind = CommandNodeKind::FieldHq { hex: new_coord };
        }
        Ok(())
    }

    /// Removes a `FieldHq` once zero directly attached active entities (map-deployed or embarked)
    /// reference it, reparenting any minor-nation defaults and production queue items referencing
    /// `node_id` onto the `FieldHq`'s parent `TheaterBranchCommand`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::CommandTreeViolation`] with zero
    /// mutation if `node_id` is not a `FieldHq` or still holds attached subordinates.
    pub fn remove_field_hq(&mut self, node_id: &CommandNodeId) -> Result<(), SimError> {
        let node = self.entities.command_nodes.get(node_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "command node does not exist")
        })?;
        let hq_coord = match node.kind {
            CommandNodeKind::FieldHq { hex } => hex,
            CommandNodeKind::NationalHighCommand | CommandNodeKind::TheaterBranchCommand => {
                return Err(SimError::new(
                    SimErrorCode::CommandTreeViolation,
                    "remove_field_hq targets only FieldHq command nodes",
                ));
            }
        };
        let parent_theater_id = node.parent.clone().ok_or_else(|| {
            SimError::new(
                SimErrorCode::CommandTreeViolation,
                "FieldHq is missing parent TheaterBranchCommand",
            )
        })?;
        if self.spatial_index.has_field_hq_subordinates(node_id) {
            return Err(SimError::new(
                SimErrorCode::CommandTreeViolation,
                "cannot remove FieldHq while active subordinates remain attached",
            ));
        }

        self.spatial_index
            .remove_field_hq(&self.static_scenario, node_id, hq_coord);
        self.entities.command_nodes.remove(node_id);
        for minor_state in self.diplomacy_weather.minor_nations.values_mut() {
            if minor_state.default_command_node_id.as_ref() == Some(node_id) {
                minor_state.default_command_node_id = Some(parent_theater_id.clone());
            }
        }
        for queue in self.economy.production_queue.values_mut() {
            for item in queue {
                if &item.command_node_id == node_id {
                    item.command_node_id = parent_theater_id.clone();
                }
            }
        }
        Ok(())
    }

    /// Reassigns an active commandable entity across same-power operational command nodes
    /// (`TheaterBranchCommand | FieldHq`), updating `field_hq_subordinates` and `command_links`
    /// atomically without rasterizing links for embarked ground units.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::CommandTreeViolation`] with zero
    /// mutation on unknown entities or illegal target command nodes.
    pub fn reassign_command(
        &mut self,
        target: CommandableEntityRef,
        new_command_node_id: CommandNodeId,
    ) -> Result<(), SimError> {
        let (owner_nation, old_command_node_id) = match &target {
            CommandableEntityRef::GroundUnit { id } => {
                let unit = self.entities.ground_units.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
                })?;
                (unit.owner_nation.clone(), unit.command_node_id.clone())
            }
            CommandableEntityRef::PortShip { id } => {
                let ship = self.entities.port_ships.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "port ship does not exist")
                })?;
                (ship.owner_nation.clone(), ship.command_node_id.clone())
            }
            CommandableEntityRef::TaskForce { id } => {
                let task_force = self.entities.task_forces.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
                })?;
                (
                    task_force.owner_nation.clone(),
                    task_force.command_node_id.clone(),
                )
            }
            CommandableEntityRef::AirWing { id } => {
                let wing = self.entities.air_wings.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "air wing does not exist")
                })?;
                (wing.owner_nation.clone(), wing.command_node_id.clone())
            }
        };

        let controller = resolve_active_entity_controller(&self.diplomacy_weather, &owner_nation)?;
        validate_operational_command_node(
            &self.entities.command_nodes,
            &new_command_node_id,
            &controller,
        )?;

        self.spatial_index.reassign_subordinate(
            &self.static_scenario,
            &self.entities,
            &target,
            &old_command_node_id,
            &new_command_node_id,
        )?;
        match &target {
            CommandableEntityRef::GroundUnit { id } => {
                if let Some(unit) = self.entities.ground_units.get_mut(id) {
                    unit.command_node_id = new_command_node_id;
                }
            }
            CommandableEntityRef::PortShip { id } => {
                if let Some(ship) = self.entities.port_ships.get_mut(id) {
                    ship.command_node_id = new_command_node_id;
                }
            }
            CommandableEntityRef::TaskForce { id } => {
                if let Some(task_force) = self.entities.task_forces.get_mut(id) {
                    task_force.command_node_id = new_command_node_id;
                }
            }
            CommandableEntityRef::AirWing { id } => {
                if let Some(wing) = self.entities.air_wings.get_mut(id) {
                    wing.command_node_id = new_command_node_id;
                }
            }
        }
        Ok(())
    }

    /// Aligns an unaligned minor nation (or spawns a `spawnable_midgame` minor) under
    /// `controlling_major_power`, optionally creating a new deterministic `TheaterBranchCommand`
    /// and matching `TheaterBranchCommander` role binding (`<= 64`-byte truncated slugs), pruning
    /// its vacated neutral `SideId` from `transient_reveals`, and refreshing `role_topology`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`],
    /// [`SimErrorCode::CommandTreeViolation`], [`SimErrorCode::TheaterLimitExceeded`], or
    /// [`SimErrorCode::RoleTopologyViolation`] with zero mutation.
    pub fn align_or_spawn_minor_nation(
        &mut self,
        minor_id: &MinorNationId,
        controlling_major_power: &MajorPowerId,
        target_command_node: Option<CommandNodeId>,
    ) -> Result<CommandNodeId, SimError> {
        let minor = self
            .diplomacy_weather
            .minor_nations
            .get(minor_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
            })?;
        let controller = self
            .diplomacy_weather
            .major_powers
            .get(controlling_major_power)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "controlling major power does not exist",
                )
            })?;
        if minor.controlling_major_power.is_some() || minor.capitulated || controller.capitulated {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "minor nation is already aligned/capitulated or controlling power has capitulated",
            ));
        }

        let old_neutral_side_id = minor.side_id.clone();
        let controller_side_id = controller.side_id.clone();
        let controller_belligerent = controller.belligerent;

        let new_theater_plan = match target_command_node {
            Some(existing_node_id) => {
                validate_operational_command_node(
                    &self.entities.command_nodes,
                    &existing_node_id,
                    controlling_major_power,
                )?;
                (existing_node_id, None)
            }
            None => {
                let mut existing_theater_count: usize = 0;
                let mut high_command_id: Option<CommandNodeId> = None;
                for (node_id, node) in &self.entities.command_nodes {
                    if &node.major_power_id != controlling_major_power {
                        continue;
                    }
                    match node.kind {
                        CommandNodeKind::NationalHighCommand => {
                            high_command_id = Some(node_id.clone());
                        }
                        CommandNodeKind::TheaterBranchCommand => {
                            existing_theater_count = existing_theater_count.saturating_add(1);
                        }
                        CommandNodeKind::FieldHq { .. } => {}
                    }
                }
                if existing_theater_count >= MAX_THEATERS_PER_POWER {
                    return Err(SimError::new(
                        SimErrorCode::TheaterLimitExceeded,
                        "controlling major power reached MAX_THEATERS_PER_POWER ceiling",
                    ));
                }
                let parent_high_command = high_command_id.ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::CommandTreeViolation,
                        "controlling major power is missing NationalHighCommand",
                    )
                })?;

                let existing_roles = self
                    .entities
                    .power_roles
                    .get(controlling_major_power)
                    .ok_or_else(|| {
                        SimError::new(
                            SimErrorCode::RoleTopologyViolation,
                            "controlling major power missing from power_roles",
                        )
                    })?;

                let created_node_id = probe_truncated_slug(
                    "minor_theater_",
                    minor_id.as_str(),
                    |candidate| {
                        CommandNodeId::new(candidate).map_err(|_| {
                            SimError::new(
                                SimErrorCode::InvalidStateTransition,
                                "generated minor theater CommandNodeId violated slug constraints",
                            )
                        })
                    },
                    |candidate| self.entities.command_nodes.contains_key(candidate),
                )?;
                let created_role_id = probe_truncated_slug(
                    "minor_role_",
                    minor_id.as_str(),
                    |candidate| {
                        RoleId::new(candidate).map_err(|_| {
                            SimError::new(
                                SimErrorCode::InvalidStateTransition,
                                "generated minor theater RoleId violated slug constraints",
                            )
                        })
                    },
                    |candidate| existing_roles.contains_key(candidate),
                )?;

                let created_node_state = CommandNodeState {
                    major_power_id: controlling_major_power.clone(),
                    parent: Some(parent_high_command),
                    kind: CommandNodeKind::TheaterBranchCommand,
                };
                let created_role_binding = RoleBindingDef {
                    archetype: RoleArchetype::TheaterBranchCommander,
                    command_node_id: created_node_id.clone(),
                };
                (
                    created_node_id,
                    Some((created_node_state, created_role_id, created_role_binding)),
                )
            }
        };

        let (resolved_node_id, created_binding) = new_theater_plan;
        if let Some((node_state, role_id, role_binding)) = created_binding {
            self.entities
                .command_nodes
                .insert(resolved_node_id.clone(), node_state);
            if let Some(power_roles) = self.entities.power_roles.get_mut(controlling_major_power) {
                power_roles.insert(role_id, role_binding);
            }
            self.role_topology =
                build_role_topology(&self.static_scenario, &self.hexes, &self.entities)?;
        }

        if let Some(minor_mut) = self.diplomacy_weather.minor_nations.get_mut(minor_id) {
            minor_mut.side_id = controller_side_id;
            minor_mut.controlling_major_power = Some(controlling_major_power.clone());
            minor_mut.default_command_node_id = Some(resolved_node_id.clone());
            minor_mut.belligerent = controller_belligerent;
            minor_mut.spawned = true;
            minor_mut.alignment = None;
        }
        if matches!(
            self.static_scenario.sides().get(&old_neutral_side_id),
            Some(SideDef::Neutral)
        ) {
            self.transient_reveals.remove(&old_neutral_side_id);
        }

        Ok(resolved_node_id)
    }
}
