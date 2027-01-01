//! Forward-only `CINV-6` command-tree (`FieldHq`), `reassign_command`, and runtime minor-nation
//! alignment/spawning mutators (including deterministic `<= 64`-byte slug truncation and derived
//! `RoleTopology` refreshes) (`INV-2`, `INV-3`, `INV-4`).

use scenario_schema::{
    CommandNodeId, CommandNodeKind, HexId, MajorPowerId, MinorNationId, NationId, RoleArchetype,
    RoleBindingDef, RoleId, SideDef,
};

use crate::MAX_THEATERS_PER_POWER;
use crate::checkpoint::{
    build_role_topology, resolve_active_entity_controller, validate_operational_command_node,
};
use crate::dto::CommandableEntityRef;
use crate::error::{SimError, SimErrorCode};
use crate::state::WorldState;
use crate::types::{CommandNodeState, GroundUnitLocation};

/// Maximum UTF-8 byte length permitted for canonical scenario/runtime identifier slugs.
const MAX_SLUG_BYTES: usize = 64;

/// Planned theater command node and role binding to install when spawning a new minor theater.
struct MinorTheaterBindingPlan {
    command_node_id: CommandNodeId,
    command_node_state: CommandNodeState,
    role_id: RoleId,
    role_binding: RoleBindingDef,
}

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
        let available_base_length = MAX_SLUG_BYTES
            .checked_sub(prefix.len().saturating_add(suffix.len()))
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "truncated slug prefix and suffix exceeded 64-byte limit",
                )
            })?;
        let base_slice_length = base.len().min(available_base_length);
        let truncated_base = base.get(..base_slice_length).ok_or_else(|| {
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
    /// Resolves `(owner_nation, command_node_id)` for an existing commandable entity reference.
    fn commandable_entity_owner_and_node(
        &self,
        target: &CommandableEntityRef,
    ) -> Result<(NationId, CommandNodeId), SimError> {
        match target {
            CommandableEntityRef::GroundUnit { id } => {
                let unit = self.entities.ground_units.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "ground unit does not exist")
                })?;
                Ok((unit.owner_nation.clone(), unit.command_node_id.clone()))
            }
            CommandableEntityRef::PortShip { id } => {
                let ship = self.entities.port_ships.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "port ship does not exist")
                })?;
                Ok((ship.owner_nation.clone(), ship.command_node_id.clone()))
            }
            CommandableEntityRef::TaskForce { id } => {
                let task_force = self.entities.task_forces.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "task force does not exist")
                })?;
                Ok((
                    task_force.owner_nation.clone(),
                    task_force.command_node_id.clone(),
                ))
            }
            CommandableEntityRef::AirWing { id } => {
                let air_wing = self.entities.air_wings.get(id).ok_or_else(|| {
                    SimError::new(SimErrorCode::UnknownEntity, "air wing does not exist")
                })?;
                Ok((
                    air_wing.owner_nation.clone(),
                    air_wing.command_node_id.clone(),
                ))
            }
        }
    }

    /// Plans a deterministic `<= 64`-byte theater command node and role binding for an aligning minor nation.
    fn plan_minor_theater_binding(
        &self,
        minor_id: &MinorNationId,
        controlling_major_power: &MajorPowerId,
    ) -> Result<MinorTheaterBindingPlan, SimError> {
        let mut existing_theater_count: usize = 0;
        let mut high_command_id: Option<CommandNodeId> = None;
        for (node_id, command_node) in &self.entities.command_nodes {
            if &command_node.major_power_id != controlling_major_power {
                continue;
            }
            match command_node.kind {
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

        let command_node_id = probe_truncated_slug(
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
        let role_id = probe_truncated_slug(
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

        let command_node_state = CommandNodeState {
            major_power_id: controlling_major_power.clone(),
            parent: Some(parent_high_command),
            kind: CommandNodeKind::TheaterBranchCommand,
        };
        let role_binding = RoleBindingDef {
            archetype: RoleArchetype::TheaterBranchCommander,
            command_node_id: command_node_id.clone(),
        };
        Ok(MinorTheaterBindingPlan {
            command_node_id,
            command_node_state,
            role_id,
            role_binding,
        })
    }

    /// Atomically applies a planned minor theater binding and rebuilds `role_topology`, reverting on error.
    fn apply_minor_theater_binding(
        &mut self,
        controlling_major_power: &MajorPowerId,
        plan: MinorTheaterBindingPlan,
    ) -> Result<(), SimError> {
        let MinorTheaterBindingPlan {
            command_node_id,
            command_node_state,
            role_id,
            role_binding,
        } = plan;
        let previous_node = self
            .entities
            .command_nodes
            .insert(command_node_id.clone(), command_node_state);
        let previous_role = self
            .entities
            .power_roles
            .get_mut(controlling_major_power)
            .map(|power_roles| power_roles.insert(role_id.clone(), role_binding));

        match build_role_topology(&self.static_scenario, &self.hexes, &self.entities) {
            Ok(updated_topology) => {
                self.role_topology = updated_topology;
                Ok(())
            }
            Err(error) => {
                match previous_node {
                    Some(original_node) => {
                        self.entities
                            .command_nodes
                            .insert(command_node_id, original_node);
                    }
                    None => {
                        self.entities.command_nodes.remove(&command_node_id);
                    }
                }
                if let Some(previous_binding) = previous_role
                    && let Some(power_roles) =
                        self.entities.power_roles.get_mut(controlling_major_power)
                {
                    match previous_binding {
                        Some(original_binding) => {
                            power_roles.insert(role_id, original_binding);
                        }
                        None => {
                            power_roles.remove(&role_id);
                        }
                    }
                }
                Err(error)
            }
        }
    }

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
        let hex_coordinate = self.static_scenario.hex_coord(hex)?;

        self.spatial_index
            .insert_field_hq(&self.static_scenario, &node_id, hex_coordinate)?;
        self.entities.command_nodes.insert(
            node_id,
            CommandNodeState {
                major_power_id,
                parent: Some(parent_theater_id),
                kind: CommandNodeKind::FieldHq {
                    hex: hex_coordinate,
                },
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
        let command_node = self.entities.command_nodes.get(node_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "command node does not exist")
        })?;
        let previous_coordinate = match command_node.kind {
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
        let destination_coordinate = self.static_scenario.hex_coord(dest_hex)?;

        self.spatial_index.move_field_hq(
            &self.static_scenario,
            &self.entities,
            node_id,
            previous_coordinate,
            destination_coordinate,
        )?;
        if let Some(command_node_mut) = self.entities.command_nodes.get_mut(node_id) {
            command_node_mut.kind = CommandNodeKind::FieldHq {
                hex: destination_coordinate,
            };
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
        let command_node = self.entities.command_nodes.get(node_id).ok_or_else(|| {
            SimError::new(SimErrorCode::UnknownEntity, "command node does not exist")
        })?;
        let field_hq_coordinate = match command_node.kind {
            CommandNodeKind::FieldHq { hex } => hex,
            CommandNodeKind::NationalHighCommand | CommandNodeKind::TheaterBranchCommand => {
                return Err(SimError::new(
                    SimErrorCode::CommandTreeViolation,
                    "remove_field_hq targets only FieldHq command nodes",
                ));
            }
        };
        let parent_theater_id = command_node.parent.clone().ok_or_else(|| {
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
            .remove_field_hq(&self.static_scenario, node_id, field_hq_coordinate);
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

    /// Updates the stored `command_node_id` on an active commandable entity after spatial updates.
    fn set_entity_command_node(
        &mut self,
        target: &CommandableEntityRef,
        new_command_node_id: CommandNodeId,
    ) {
        match target {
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
                if let Some(air_wing) = self.entities.air_wings.get_mut(id) {
                    air_wing.command_node_id = new_command_node_id;
                }
            }
        }
    }

    /// Collects every active commandable entity owned by `owner_nation` with its current command node.
    fn collect_nation_commandable_entities(
        &self,
        owner_nation: &NationId,
    ) -> Vec<(CommandableEntityRef, CommandNodeId)> {
        let mut collected = Vec::new();
        for (unit_id, unit) in &self.entities.ground_units {
            if &unit.owner_nation == owner_nation {
                collected.push((
                    CommandableEntityRef::GroundUnit {
                        id: unit_id.clone(),
                    },
                    unit.command_node_id.clone(),
                ));
            }
        }
        for (ship_id, ship) in &self.entities.port_ships {
            if &ship.owner_nation == owner_nation {
                collected.push((
                    CommandableEntityRef::PortShip {
                        id: ship_id.clone(),
                    },
                    ship.command_node_id.clone(),
                ));
            }
        }
        for (task_force_id, task_force) in &self.entities.task_forces {
            if &task_force.owner_nation == owner_nation {
                collected.push((
                    CommandableEntityRef::TaskForce {
                        id: task_force_id.clone(),
                    },
                    task_force.command_node_id.clone(),
                ));
            }
        }
        for (air_wing_id, air_wing) in &self.entities.air_wings {
            if &air_wing.owner_nation == owner_nation {
                collected.push((
                    CommandableEntityRef::AirWing {
                        id: air_wing_id.clone(),
                    },
                    air_wing.command_node_id.clone(),
                ));
            }
        }
        collected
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
        let (owner_nation, previous_command_node_id) =
            self.commandable_entity_owner_and_node(&target)?;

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
            &previous_command_node_id,
            &new_command_node_id,
        )?;
        self.set_entity_command_node(&target, new_command_node_id);
        Ok(())
    }

    /// Validates that transferring `minor_nation` will not violate mixed-nation task force ship
    /// conservation or non-belligerent cross-nation embarkation invariants (`CINV-6`).
    fn validate_minor_transfer_custody(
        &self,
        minor_nation: &NationId,
        minor_belligerent: bool,
    ) -> Result<(), SimError> {
        for task_force in self.entities.task_forces.values() {
            if task_force.owner_nation == *minor_nation {
                if task_force
                    .ships
                    .values()
                    .any(|ship| ship.owner_nation != *minor_nation)
                {
                    return Err(SimError::new(
                        SimErrorCode::ShipConservationViolation,
                        "minor task force contains ships owned by another nation",
                    ));
                }
                if !minor_belligerent {
                    for embarked_unit_id in &task_force.embarked_ground_units {
                        let embarked_unit = self
                            .entities
                            .ground_units
                            .get(embarked_unit_id)
                            .ok_or_else(|| {
                                SimError::new(
                                    SimErrorCode::UnknownEntity,
                                    "embarked ground unit does not exist",
                                )
                            })?;
                        if embarked_unit.owner_nation != *minor_nation {
                            return Err(SimError::new(
                                SimErrorCode::BelligerentRequired,
                                "non-belligerent minor task force carries another nation's unit",
                            ));
                        }
                    }
                }
            } else if task_force
                .ships
                .values()
                .any(|ship| ship.owner_nation == *minor_nation)
            {
                return Err(SimError::new(
                    SimErrorCode::ShipConservationViolation,
                    "minor ships are embarked inside another nation's task force",
                ));
            }
        }

        if !minor_belligerent {
            for unit in self.entities.ground_units.values() {
                if unit.owner_nation != *minor_nation {
                    continue;
                }
                if let GroundUnitLocation::Embarked { task_force_id } = &unit.location {
                    let task_force =
                        self.entities
                            .task_forces
                            .get(task_force_id)
                            .ok_or_else(|| {
                                SimError::new(
                                    SimErrorCode::UnknownEntity,
                                    "embarked ground unit references unknown task force",
                                )
                            })?;
                    if task_force.owner_nation != *minor_nation {
                        return Err(SimError::new(
                            SimErrorCode::BelligerentRequired,
                            "non-belligerent minor unit is embarked on another nation's task force",
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Moves all `minor_nation` production queue items from `previous_controller` to
    /// `new_controlling_major_power`, preserving relative order and reparenting `command_node_id`.
    fn migrate_minor_production_queue(
        &mut self,
        minor_nation: &NationId,
        previous_controller: &MajorPowerId,
        new_controlling_major_power: &MajorPowerId,
        resolved_node_id: &CommandNodeId,
    ) {
        let mut migrated_items = Vec::new();
        if let Some(previous_queue) = self.economy.production_queue.get_mut(previous_controller) {
            let mut retained_items = Vec::with_capacity(previous_queue.len());
            for mut item in previous_queue.drain(..) {
                if item.owner_nation == *minor_nation {
                    item.command_node_id = resolved_node_id.clone();
                    migrated_items.push(item);
                } else {
                    retained_items.push(item);
                }
            }
            *previous_queue = retained_items;
        }
        if !migrated_items.is_empty()
            && let Some(new_queue) = self
                .economy
                .production_queue
                .get_mut(new_controlling_major_power)
        {
            new_queue.extend(migrated_items);
        }
    }

    /// Transfers control of an active aligned minor nation to another active major power on the
    /// same side and matching belligerency, reparenting all of the minor's active forces and
    /// migrating its `production_queue` items onto the new controller's resolved operational
    /// command node while preserving `CINV-6`.
    ///
    /// Returns the existing or newly created operational [`CommandNodeId`] assigned as the minor
    /// nation's `default_command_node_id`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`],
    /// [`SimErrorCode::ImmutableSideViolation`], [`SimErrorCode::BelligerentRequired`],
    /// [`SimErrorCode::ShipConservationViolation`], [`SimErrorCode::CommandTreeViolation`],
    /// [`SimErrorCode::TheaterLimitExceeded`], or [`SimErrorCode::RoleTopologyViolation`] with
    /// zero mutation.
    pub fn transfer_minor_control(
        &mut self,
        minor_id: &MinorNationId,
        new_controlling_major_power: &MajorPowerId,
        target_command_node: Option<CommandNodeId>,
    ) -> Result<CommandNodeId, SimError> {
        let minor = self
            .diplomacy_weather
            .minor_nations
            .get(minor_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "minor nation does not exist")
            })?;
        let new_controller = self
            .diplomacy_weather
            .major_powers
            .get(new_controlling_major_power)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "new controlling major power does not exist",
                )
            })?;

        let previous_controller = minor.controlling_major_power.clone().ok_or_else(|| {
            SimError::new(
                SimErrorCode::InvalidStateTransition,
                "unaligned minor nation cannot transfer control",
            )
        })?;
        let minor_belligerent = minor.belligerent;
        if !minor.spawned
            || minor.capitulated
            || new_controller.capitulated
            || &previous_controller == new_controlling_major_power
        {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "minor nation or target controller is ineligible for control transfer",
            ));
        }
        if minor.side_id != new_controller.side_id {
            return Err(SimError::new(
                SimErrorCode::ImmutableSideViolation,
                "minor control transfer must stay within the same side",
            ));
        }
        if minor_belligerent != new_controller.belligerent {
            return Err(SimError::new(
                SimErrorCode::BelligerentRequired,
                "minor control transfer requires matching belligerency",
            ));
        }

        let minor_nation = NationId::Minor {
            id: minor_id.clone(),
        };
        self.validate_minor_transfer_custody(&minor_nation, minor_belligerent)?;

        let (resolved_node_id, planned_binding) = match target_command_node {
            Some(existing_node_id) => {
                validate_operational_command_node(
                    &self.entities.command_nodes,
                    &existing_node_id,
                    new_controlling_major_power,
                )?;
                (existing_node_id, None)
            }
            None => {
                let theater_plan =
                    self.plan_minor_theater_binding(minor_id, new_controlling_major_power)?;
                (theater_plan.command_node_id.clone(), Some(theater_plan))
            }
        };

        let entities_to_reparent = self.collect_nation_commandable_entities(&minor_nation);

        if let Some(theater_plan) = planned_binding {
            self.apply_minor_theater_binding(new_controlling_major_power, theater_plan)?;
        }
        for (entity_ref, previous_node_id) in entities_to_reparent {
            self.spatial_index.reassign_subordinate(
                &self.static_scenario,
                &self.entities,
                &entity_ref,
                &previous_node_id,
                &resolved_node_id,
            )?;
            self.set_entity_command_node(&entity_ref, resolved_node_id.clone());
        }
        if let Some(minor_mut) = self.diplomacy_weather.minor_nations.get_mut(minor_id) {
            minor_mut.controlling_major_power = Some(new_controlling_major_power.clone());
            minor_mut.default_command_node_id = Some(resolved_node_id.clone());
        }
        self.migrate_minor_production_queue(
            &minor_nation,
            &previous_controller,
            new_controlling_major_power,
            &resolved_node_id,
        );

        Ok(resolved_node_id)
    }

    /// Aligns an unaligned minor nation (or spawns a `spawnable_midgame` minor) under
    /// `controlling_major_power`, optionally creating a new deterministic `TheaterBranchCommand`
    /// and matching `TheaterBranchCommander` role binding (`<= 64`-byte truncated slugs), pruning
    /// its vacated neutral `SideId` from `transient_reveals`, and refreshing `role_topology`.
    ///
    /// Returns the resolved existing or newly created operational [`CommandNodeId`] assigned as the
    /// minor nation's `default_command_node_id`.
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

        let previous_neutral_side_id = minor.side_id.clone();
        let controller_side_id = controller.side_id.clone();
        let controller_belligerent = controller.belligerent;

        let resolved_node_id = match target_command_node {
            Some(existing_node_id) => {
                validate_operational_command_node(
                    &self.entities.command_nodes,
                    &existing_node_id,
                    controlling_major_power,
                )?;
                existing_node_id
            }
            None => {
                let theater_plan =
                    self.plan_minor_theater_binding(minor_id, controlling_major_power)?;
                let created_node_id = theater_plan.command_node_id.clone();
                self.apply_minor_theater_binding(controlling_major_power, theater_plan)?;
                created_node_id
            }
        };

        if let Some(minor_mut) = self.diplomacy_weather.minor_nations.get_mut(minor_id) {
            minor_mut.side_id = controller_side_id;
            minor_mut.controlling_major_power = Some(controlling_major_power.clone());
            minor_mut.default_command_node_id = Some(resolved_node_id.clone());
            minor_mut.belligerent = controller_belligerent;
            minor_mut.spawned = true;
            minor_mut.alignment = None;
        }
        if matches!(
            self.static_scenario.sides().get(&previous_neutral_side_id),
            Some(SideDef::Neutral)
        ) {
            self.transient_reveals.remove(&previous_neutral_side_id);
        }

        Ok(resolved_node_id)
    }
}
