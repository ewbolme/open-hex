//! Derived in-memory `DynamicSpatialIndex` providing `O(1)` ground-unit occupancy with recycled
//! `UnitSlot`s, `16x16` chunk entity sets, integer supercover `FieldHq` command links, and direct
//! `FieldHq` subordinate tracking (`CINV-6`, `CINV-8`, `RSK-019`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingId, AttachmentId, CommandNodeId, CommandNodeKind, HexCoord, HexId, ShipId, TaskForceId,
    UnitId,
};

use crate::dto::CommandableEntityRef;
use crate::error::{SimError, SimErrorCode};
use crate::static_scenario::{StaticScenario, chunk_index_for_coord, supercover_chunk_indices};
use crate::types::{CommandLinkRef, EntityState, GroundUnitLocation};

/// Compact 4-byte slot index into `DynamicSpatialIndex::unit_slots` for `O(1)` occupancy lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct UnitSlot(pub(crate) u32);

/// Read-only borrowed view of a single `16x16` chunk's dynamic entities and command links (`CINV-8`).
#[derive(Debug, Clone, Copy)]
pub struct DynamicChunkRef<'a> {
    /// Ground units located in this chunk.
    pub ground_units: &'a BTreeSet<UnitId>,
    /// Naval task forces located in this chunk.
    pub task_forces: &'a BTreeSet<TaskForceId>,
    /// Air wings stationed in this chunk.
    pub air_wings: &'a BTreeSet<AirWingId>,
    /// Port ships stationed in this chunk.
    pub port_ships: &'a BTreeSet<ShipId>,
    /// On-map Field HQs stationed in this chunk.
    pub field_hqs: &'a BTreeSet<CommandNodeId>,
    /// Fixed hex attachments located in this chunk.
    pub fixed_attachments: &'a BTreeSet<AttachmentId>,
    /// Rasterized Field HQ command links intersecting this chunk.
    pub command_links: &'a BTreeSet<CommandLinkRef>,
}

/// Per-`16x16`-chunk dynamic entity and rasterized command-link buckets.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DynamicChunkEntities {
    pub(crate) ground_units: BTreeSet<UnitId>,
    pub(crate) task_forces: BTreeSet<TaskForceId>,
    pub(crate) air_wings: BTreeSet<AirWingId>,
    pub(crate) port_ships: BTreeSet<ShipId>,
    pub(crate) field_hqs: BTreeSet<CommandNodeId>,
    pub(crate) fixed_attachments: BTreeSet<AttachmentId>,
    pub(crate) command_links: BTreeSet<CommandLinkRef>,
}

/// Derived spatial cache maintained atomically by forward-only `CINV-6` mutators and audited by
/// `WorldState::verify_cinv6` (excluded from `WorldDynamicState` serde and `WorldStateHash`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DynamicSpatialIndex {
    hex_ground_occupancy: Vec<Option<UnitSlot>>,
    unit_slots: Vec<Option<UnitId>>,
    free_unit_slots: Vec<UnitSlot>,
    field_hq_subordinates: BTreeMap<CommandNodeId, BTreeSet<CommandableEntityRef>>,
    dynamic_chunk_index: Vec<DynamicChunkEntities>,
}

impl DynamicSpatialIndex {
    /// Allocates an empty spatial index sized to `static_scenario`.
    fn empty(static_scenario: &StaticScenario) -> Self {
        let hex_count = static_scenario.static_hexes().len();
        let chunk_count =
            usize::from(static_scenario.chunk_cols()) * usize::from(static_scenario.chunk_rows());
        Self {
            hex_ground_occupancy: vec![None; hex_count],
            unit_slots: Vec::new(),
            free_unit_slots: Vec::new(),
            field_hq_subordinates: BTreeMap::new(),
            dynamic_chunk_index: vec![DynamicChunkEntities::default(); chunk_count],
        }
    }

    /// Rebuilds the complete [`DynamicSpatialIndex`] deterministically from validated `entities`.
    pub(crate) fn rebuild(
        static_scenario: &StaticScenario,
        entities: &EntityState,
    ) -> Result<Self, SimError> {
        let mut index = Self::empty(static_scenario);

        for (node_id, node) in &entities.command_nodes {
            if let CommandNodeKind::FieldHq { hex } = node.kind {
                index.insert_field_hq(static_scenario, node_id, hex)?;
            }
        }

        for (unit_id, unit) in &entities.ground_units {
            match &unit.location {
                GroundUnitLocation::LandHex { hex } => {
                    index.insert_land_ground_unit(
                        static_scenario,
                        entities,
                        unit_id,
                        *hex,
                        &unit.command_node_id,
                    )?;
                }
                GroundUnitLocation::Embarked { .. } => {
                    index.register_subordinate_if_field_hq(
                        entities,
                        &unit.command_node_id,
                        CommandableEntityRef::GroundUnit {
                            id: unit_id.clone(),
                        },
                    );
                }
            }
        }

        for (ship_id, ship) in &entities.port_ships {
            index.insert_port_ship(
                static_scenario,
                entities,
                ship_id,
                ship.port_hex,
                &ship.command_node_id,
            )?;
        }

        for (task_force_id, task_force) in &entities.task_forces {
            index.insert_task_force(
                static_scenario,
                entities,
                task_force_id,
                task_force.sea_hex,
                &task_force.command_node_id,
            )?;
        }

        for (air_wing_id, air_wing) in &entities.air_wings {
            index.insert_air_wing(
                static_scenario,
                entities,
                air_wing_id,
                air_wing.airfield_hex,
                &air_wing.command_node_id,
            )?;
        }

        for (attachment_id, attachment) in &entities.fixed_attachments {
            index.insert_fixed_attachment(static_scenario, attachment_id, attachment.hex)?;
        }

        Ok(index)
    }

    /// Looks up the occupying primary ground unit at `hex` in `O(1)` time.
    pub(crate) fn ground_unit_at(&self, hex: HexId) -> Option<&UnitId> {
        let hex_index = usize::try_from(hex.0).ok()?;
        let slot = (*self.hex_ground_occupancy.get(hex_index)?)?;
        let slot_index = usize::try_from(slot.0).ok()?;
        self.unit_slots.get(slot_index)?.as_ref()
    }

    /// Returns the dynamic chunk bucket at `chunk_index`, if in bounds.
    pub(crate) fn dynamic_chunk(&self, chunk_index: usize) -> Option<&DynamicChunkEntities> {
        self.dynamic_chunk_index.get(chunk_index)
    }

    /// Returns `true` when `hq_id` has one or more directly attached subordinates (including embarked units).
    pub(crate) fn has_field_hq_subordinates(&self, hq_id: &CommandNodeId) -> bool {
        self.field_hq_subordinates
            .get(hq_id)
            .is_some_and(|subordinates| !subordinates.is_empty())
    }

    /// Allocates a recycled or fresh [`UnitSlot`] for `unit_id`.
    fn allocate_unit_slot(&mut self, unit_id: UnitId) -> Result<UnitSlot, SimError> {
        if let Some(recycled_slot) = self.free_unit_slots.pop() {
            let slot_index = usize::try_from(recycled_slot.0).map_err(|_| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "unit slot index overflowed usize",
                )
            })?;
            let entry = self.unit_slots.get_mut(slot_index).ok_or_else(|| {
                SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "recycled unit slot lies out of bounds",
                )
            })?;
            *entry = Some(unit_id);
            Ok(recycled_slot)
        } else {
            let next_index = u32::try_from(self.unit_slots.len()).map_err(|_| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "unit slot table exceeded u32 capacity",
                )
            })?;
            self.unit_slots.push(Some(unit_id));
            Ok(UnitSlot(next_index))
        }
    }

    /// Recycles `slot` back onto `free_unit_slots`.
    fn recycle_unit_slot(&mut self, slot: UnitSlot) {
        if let Ok(slot_index) = usize::try_from(slot.0)
            && let Some(entry) = self.unit_slots.get_mut(slot_index)
        {
            *entry = None;
            self.free_unit_slots.push(slot);
        }
    }

    /// Returns the chunk index for an in-bounds [`HexId`].
    fn chunk_for_hex(static_scenario: &StaticScenario, hex: HexId) -> Result<usize, SimError> {
        let coord = static_scenario.hex_coord(hex)?;
        Ok(chunk_index_for_coord(coord, static_scenario.chunk_cols()))
    }

    /// Resolves the on-map coordinate of `node_id` if it is a `FieldHq`.
    fn field_hq_coord(entities: &EntityState, node_id: &CommandNodeId) -> Option<HexCoord> {
        match entities.command_nodes.get(node_id)?.kind {
            CommandNodeKind::FieldHq { hex } => Some(hex),
            CommandNodeKind::NationalHighCommand | CommandNodeKind::TheaterBranchCommand => None,
        }
    }

    /// Registers `subordinate` under `node_id` in `field_hq_subordinates` if `node_id` is a `FieldHq`.
    fn register_subordinate_if_field_hq(
        &mut self,
        entities: &EntityState,
        node_id: &CommandNodeId,
        subordinate: CommandableEntityRef,
    ) {
        if Self::field_hq_coord(entities, node_id).is_some() {
            self.field_hq_subordinates
                .entry(node_id.clone())
                .or_default()
                .insert(subordinate);
        }
    }

    /// Removes `subordinate` from `node_id` in `field_hq_subordinates`, stripping empty sets.
    fn unregister_subordinate(
        &mut self,
        node_id: &CommandNodeId,
        subordinate: &CommandableEntityRef,
    ) {
        if let Some(subordinates) = self.field_hq_subordinates.get_mut(node_id) {
            subordinates.remove(subordinate);
            if subordinates.is_empty() {
                self.field_hq_subordinates.remove(node_id);
            }
        }
    }

    /// Inserts (`insert == true`) or removes (`insert == false`) `link` across all supercover
    /// chunks spanning `hq_coord..=subordinate_coord`.
    fn update_command_link(
        &mut self,
        static_scenario: &StaticScenario,
        hq_coord: HexCoord,
        subordinate_coord: HexCoord,
        link: &CommandLinkRef,
        insert: bool,
    ) {
        for chunk_index in
            supercover_chunk_indices(hq_coord, subordinate_coord, static_scenario.chunk_cols())
        {
            if let Some(chunk) = self.dynamic_chunk_index.get_mut(chunk_index) {
                if insert {
                    chunk.command_links.insert(link.clone());
                } else {
                    chunk.command_links.remove(link);
                }
            }
        }
    }

    /// Inserts an on-map subordinate into its chunk bucket, `field_hq_subordinates`, and
    /// rasterized `command_links`.
    #[allow(clippy::too_many_arguments)]
    fn insert_on_map_subordinate<Id: Ord + Clone>(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        entity_id: &Id,
        hex: HexId,
        command_node_id: &CommandNodeId,
        subordinate: CommandableEntityRef,
        select_bucket: impl FnOnce(&mut DynamicChunkEntities) -> &mut BTreeSet<Id>,
    ) -> Result<(), SimError> {
        let chunk_index = Self::chunk_for_hex(static_scenario, hex)?;
        let subordinate_coord = static_scenario.hex_coord(hex)?;
        if let Some(chunk) = self.dynamic_chunk_index.get_mut(chunk_index) {
            select_bucket(chunk).insert(entity_id.clone());
        }
        if let Some(hq_coord) = Self::field_hq_coord(entities, command_node_id) {
            self.field_hq_subordinates
                .entry(command_node_id.clone())
                .or_default()
                .insert(subordinate.clone());
            let link = CommandLinkRef {
                hq_id: command_node_id.clone(),
                subordinate,
            };
            self.update_command_link(static_scenario, hq_coord, subordinate_coord, &link, true);
        }
        Ok(())
    }

    /// Moves an on-map subordinate between chunk buckets and re-rasterizes its `FieldHq` command link.
    #[allow(clippy::too_many_arguments)]
    fn move_on_map_subordinate<Id: Ord + Clone>(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        entity_id: &Id,
        old_hex: HexId,
        new_hex: HexId,
        command_node_id: &CommandNodeId,
        subordinate: CommandableEntityRef,
        select_bucket: impl Fn(&mut DynamicChunkEntities) -> &mut BTreeSet<Id>,
    ) -> Result<(), SimError> {
        if old_hex == new_hex {
            return Ok(());
        }
        let old_chunk = Self::chunk_for_hex(static_scenario, old_hex)?;
        let new_chunk = Self::chunk_for_hex(static_scenario, new_hex)?;
        let old_coord = static_scenario.hex_coord(old_hex)?;
        let new_coord = static_scenario.hex_coord(new_hex)?;
        if old_chunk != new_chunk {
            if let Some(chunk) = self.dynamic_chunk_index.get_mut(old_chunk) {
                select_bucket(chunk).remove(entity_id);
            }
            if let Some(chunk) = self.dynamic_chunk_index.get_mut(new_chunk) {
                select_bucket(chunk).insert(entity_id.clone());
            }
        }
        if let Some(hq_coord) = Self::field_hq_coord(entities, command_node_id) {
            let link = CommandLinkRef {
                hq_id: command_node_id.clone(),
                subordinate,
            };
            self.update_command_link(static_scenario, hq_coord, old_coord, &link, false);
            self.update_command_link(static_scenario, hq_coord, new_coord, &link, true);
        }
        Ok(())
    }

    /// Removes an on-map subordinate from its chunk bucket, `command_links`, and optionally
    /// `field_hq_subordinates`.
    #[allow(clippy::too_many_arguments)]
    fn remove_on_map_subordinate<Id: Ord>(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        entity_id: &Id,
        hex: HexId,
        command_node_id: &CommandNodeId,
        subordinate: &CommandableEntityRef,
        unregister_subordinate: bool,
        select_bucket: impl FnOnce(&mut DynamicChunkEntities) -> &mut BTreeSet<Id>,
    ) -> Result<(), SimError> {
        let chunk_index = Self::chunk_for_hex(static_scenario, hex)?;
        let subordinate_coord = static_scenario.hex_coord(hex)?;
        if let Some(chunk) = self.dynamic_chunk_index.get_mut(chunk_index) {
            select_bucket(chunk).remove(entity_id);
        }
        if let Some(hq_coord) = Self::field_hq_coord(entities, command_node_id) {
            let link = CommandLinkRef {
                hq_id: command_node_id.clone(),
                subordinate: subordinate.clone(),
            };
            self.update_command_link(static_scenario, hq_coord, subordinate_coord, &link, false);
        }
        if unregister_subordinate {
            self.unregister_subordinate(command_node_id, subordinate);
        }
        Ok(())
    }

    /// Registers a land-deployed ground unit in occupancy, chunk index, subordinates, and links.
    pub(crate) fn insert_land_ground_unit(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        unit_id: &UnitId,
        hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        let hex_index = usize::try_from(hex.0).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier is out of bounds")
        })?;
        let _ = Self::chunk_for_hex(static_scenario, hex)?;
        if hex_index >= self.hex_ground_occupancy.len() {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "hex identifier is out of bounds",
            ));
        }
        let slot = self.allocate_unit_slot(unit_id.clone())?;
        if let Some(occupancy) = self.hex_ground_occupancy.get_mut(hex_index) {
            *occupancy = Some(slot);
        }
        self.insert_on_map_subordinate(
            static_scenario,
            entities,
            unit_id,
            hex,
            command_node_id,
            CommandableEntityRef::GroundUnit {
                id: unit_id.clone(),
            },
            |chunk| &mut chunk.ground_units,
        )
    }

    /// Updates occupancy, chunk membership, and command link when a land ground unit moves.
    pub(crate) fn move_land_ground_unit(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        unit_id: &UnitId,
        old_hex: HexId,
        new_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        if old_hex == new_hex {
            return Ok(());
        }
        let old_index = usize::try_from(old_hex.0).map_err(|_| {
            SimError::new(
                SimErrorCode::OutOfBounds,
                "old hex identifier out of bounds",
            )
        })?;
        let new_index = usize::try_from(new_hex.0).map_err(|_| {
            SimError::new(
                SimErrorCode::OutOfBounds,
                "new hex identifier out of bounds",
            )
        })?;
        self.move_on_map_subordinate(
            static_scenario,
            entities,
            unit_id,
            old_hex,
            new_hex,
            command_node_id,
            CommandableEntityRef::GroundUnit {
                id: unit_id.clone(),
            },
            |chunk| &mut chunk.ground_units,
        )?;
        let moved_slot = self
            .hex_ground_occupancy
            .get_mut(old_index)
            .and_then(Option::take);
        if let Some(destination) = self.hex_ground_occupancy.get_mut(new_index) {
            *destination = moved_slot;
        }
        Ok(())
    }

    /// Transitions a ground unit from `LandHex` to `Embarked`: recycles its `UnitSlot`, clears
    /// chunk membership and `command_links`, while retaining its `field_hq_subordinates` entry.
    pub(crate) fn embark_ground_unit(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        unit_id: &UnitId,
        old_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        let old_index = usize::try_from(old_hex.0).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier out of bounds")
        })?;
        let subordinate = CommandableEntityRef::GroundUnit {
            id: unit_id.clone(),
        };
        self.remove_on_map_subordinate(
            static_scenario,
            entities,
            unit_id,
            old_hex,
            command_node_id,
            &subordinate,
            false,
            |chunk| &mut chunk.ground_units,
        )?;
        if let Some(slot) = self
            .hex_ground_occupancy
            .get_mut(old_index)
            .and_then(Option::take)
        {
            self.recycle_unit_slot(slot);
        }
        Ok(())
    }

    /// Transitions a ground unit from `Embarked` to `LandHex`: allocates a `UnitSlot`, restores
    /// occupancy and chunk membership, and re-rasterizes `command_links` if attached to a `FieldHq`.
    pub(crate) fn disembark_ground_unit(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        unit_id: &UnitId,
        destination_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        self.insert_land_ground_unit(
            static_scenario,
            entities,
            unit_id,
            destination_hex,
            command_node_id,
        )
    }

    /// Removes a ground unit (land or embarked) from occupancy, chunks, links, and subordinates.
    pub(crate) fn remove_ground_unit(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        unit_id: &UnitId,
        location: &GroundUnitLocation,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        if let GroundUnitLocation::LandHex { hex } = location {
            self.embark_ground_unit(static_scenario, entities, unit_id, *hex, command_node_id)?;
        }
        let subordinate = CommandableEntityRef::GroundUnit {
            id: unit_id.clone(),
        };
        self.unregister_subordinate(command_node_id, &subordinate);
        Ok(())
    }

    /// Inserts a `FieldHq` into its chunk bucket.
    pub(crate) fn insert_field_hq(
        &mut self,
        static_scenario: &StaticScenario,
        node_id: &CommandNodeId,
        coord: HexCoord,
    ) -> Result<(), SimError> {
        let chunk_index = chunk_index_for_coord(coord, static_scenario.chunk_cols());
        if let Some(chunk) = self.dynamic_chunk_index.get_mut(chunk_index) {
            chunk.field_hqs.insert(node_id.clone());
        }
        Ok(())
    }

    /// Moves a `FieldHq` and atomically re-rasterizes all directly attached on-map subordinates.
    pub(crate) fn move_field_hq(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        node_id: &CommandNodeId,
        old_coord: HexCoord,
        new_coord: HexCoord,
    ) -> Result<(), SimError> {
        if old_coord == new_coord {
            return Ok(());
        }
        let old_chunk = chunk_index_for_coord(old_coord, static_scenario.chunk_cols());
        let new_chunk = chunk_index_for_coord(new_coord, static_scenario.chunk_cols());
        if old_chunk != new_chunk {
            if let Some(chunk) = self.dynamic_chunk_index.get_mut(old_chunk) {
                chunk.field_hqs.remove(node_id);
            }
            if let Some(chunk) = self.dynamic_chunk_index.get_mut(new_chunk) {
                chunk.field_hqs.insert(node_id.clone());
            }
        }

        let subordinates: Vec<CommandableEntityRef> = self
            .field_hq_subordinates
            .get(node_id)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        for subordinate in subordinates {
            if let Some(subordinate_coord) =
                Self::on_map_subordinate_coord(static_scenario, entities, &subordinate)?
            {
                let link = CommandLinkRef {
                    hq_id: node_id.clone(),
                    subordinate,
                };
                self.update_command_link(
                    static_scenario,
                    old_coord,
                    subordinate_coord,
                    &link,
                    false,
                );
                self.update_command_link(
                    static_scenario,
                    new_coord,
                    subordinate_coord,
                    &link,
                    true,
                );
            }
        }
        Ok(())
    }

    /// Removes an unblocked `FieldHq` from its chunk bucket and subordinate index.
    pub(crate) fn remove_field_hq(
        &mut self,
        static_scenario: &StaticScenario,
        node_id: &CommandNodeId,
        coord: HexCoord,
    ) {
        let chunk_index = chunk_index_for_coord(coord, static_scenario.chunk_cols());
        if let Some(chunk) = self.dynamic_chunk_index.get_mut(chunk_index) {
            chunk.field_hqs.remove(node_id);
        }
        self.field_hq_subordinates.remove(node_id);
    }

    /// Registers a port ship in chunk, subordinate, and command-link indices.
    pub(crate) fn insert_port_ship(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        ship_id: &ShipId,
        port_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        self.insert_on_map_subordinate(
            static_scenario,
            entities,
            ship_id,
            port_hex,
            command_node_id,
            CommandableEntityRef::PortShip {
                id: ship_id.clone(),
            },
            |chunk| &mut chunk.port_ships,
        )
    }

    /// Relocates a port ship between ports and refreshes its `FieldHq` command link if any.
    pub(crate) fn relocate_port_ship(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        ship_id: &ShipId,
        old_hex: HexId,
        new_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        self.move_on_map_subordinate(
            static_scenario,
            entities,
            ship_id,
            old_hex,
            new_hex,
            command_node_id,
            CommandableEntityRef::PortShip {
                id: ship_id.clone(),
            },
            |chunk| &mut chunk.port_ships,
        )
    }

    /// Removes a port ship from chunk, subordinate, and command-link indices.
    pub(crate) fn remove_port_ship(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        ship_id: &ShipId,
        port_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        let subordinate = CommandableEntityRef::PortShip {
            id: ship_id.clone(),
        };
        self.remove_on_map_subordinate(
            static_scenario,
            entities,
            ship_id,
            port_hex,
            command_node_id,
            &subordinate,
            true,
            |chunk| &mut chunk.port_ships,
        )
    }

    /// Registers a task force in chunk, subordinate, and command-link indices.
    pub(crate) fn insert_task_force(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        task_force_id: &TaskForceId,
        sea_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        self.insert_on_map_subordinate(
            static_scenario,
            entities,
            task_force_id,
            sea_hex,
            command_node_id,
            CommandableEntityRef::TaskForce {
                id: task_force_id.clone(),
            },
            |chunk| &mut chunk.task_forces,
        )
    }

    /// Moves a task force and refreshes its chunk and `FieldHq` command link.
    pub(crate) fn move_task_force(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        task_force_id: &TaskForceId,
        old_hex: HexId,
        new_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        self.move_on_map_subordinate(
            static_scenario,
            entities,
            task_force_id,
            old_hex,
            new_hex,
            command_node_id,
            CommandableEntityRef::TaskForce {
                id: task_force_id.clone(),
            },
            |chunk| &mut chunk.task_forces,
        )
    }

    /// Removes a task force from chunk, subordinate, and command-link indices.
    pub(crate) fn remove_task_force(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        task_force_id: &TaskForceId,
        sea_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        let subordinate = CommandableEntityRef::TaskForce {
            id: task_force_id.clone(),
        };
        self.remove_on_map_subordinate(
            static_scenario,
            entities,
            task_force_id,
            sea_hex,
            command_node_id,
            &subordinate,
            true,
            |chunk| &mut chunk.task_forces,
        )
    }

    /// Registers an air wing in chunk, subordinate, and command-link indices.
    pub(crate) fn insert_air_wing(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        air_wing_id: &AirWingId,
        airfield_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        self.insert_on_map_subordinate(
            static_scenario,
            entities,
            air_wing_id,
            airfield_hex,
            command_node_id,
            CommandableEntityRef::AirWing {
                id: air_wing_id.clone(),
            },
            |chunk| &mut chunk.air_wings,
        )
    }

    /// Rebases an air wing and refreshes its chunk and `FieldHq` command link.
    pub(crate) fn rebase_air_wing(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        air_wing_id: &AirWingId,
        old_hex: HexId,
        new_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        self.move_on_map_subordinate(
            static_scenario,
            entities,
            air_wing_id,
            old_hex,
            new_hex,
            command_node_id,
            CommandableEntityRef::AirWing {
                id: air_wing_id.clone(),
            },
            |chunk| &mut chunk.air_wings,
        )
    }

    /// Removes an air wing from chunk, subordinate, and command-link indices.
    pub(crate) fn remove_air_wing(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        air_wing_id: &AirWingId,
        airfield_hex: HexId,
        command_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        let subordinate = CommandableEntityRef::AirWing {
            id: air_wing_id.clone(),
        };
        self.remove_on_map_subordinate(
            static_scenario,
            entities,
            air_wing_id,
            airfield_hex,
            command_node_id,
            &subordinate,
            true,
            |chunk| &mut chunk.air_wings,
        )
    }

    /// Inserts a fixed attachment into its chunk bucket.
    pub(crate) fn insert_fixed_attachment(
        &mut self,
        static_scenario: &StaticScenario,
        attachment_id: &AttachmentId,
        hex: HexId,
    ) -> Result<(), SimError> {
        let chunk_index = Self::chunk_for_hex(static_scenario, hex)?;
        if let Some(chunk) = self.dynamic_chunk_index.get_mut(chunk_index) {
            chunk.fixed_attachments.insert(attachment_id.clone());
        }
        Ok(())
    }

    /// Removes a fixed attachment from its chunk bucket.
    pub(crate) fn remove_fixed_attachment(
        &mut self,
        static_scenario: &StaticScenario,
        attachment_id: &AttachmentId,
        hex: HexId,
    ) -> Result<(), SimError> {
        let chunk_index = Self::chunk_for_hex(static_scenario, hex)?;
        if let Some(chunk) = self.dynamic_chunk_index.get_mut(chunk_index) {
            chunk.fixed_attachments.remove(attachment_id);
        }
        Ok(())
    }

    /// Updates `field_hq_subordinates` and `command_links` when an entity changes its command node
    /// (never rasterizing `command_links` for `Embarked` ground units).
    pub(crate) fn reassign_subordinate(
        &mut self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
        subordinate: &CommandableEntityRef,
        old_node_id: &CommandNodeId,
        new_node_id: &CommandNodeId,
    ) -> Result<(), SimError> {
        if old_node_id == new_node_id {
            return Ok(());
        }
        let on_map_coord = Self::on_map_subordinate_coord(static_scenario, entities, subordinate)?;

        if let Some(old_hq_coord) = Self::field_hq_coord(entities, old_node_id) {
            if let Some(subordinate_coord) = on_map_coord {
                let old_link = CommandLinkRef {
                    hq_id: old_node_id.clone(),
                    subordinate: subordinate.clone(),
                };
                self.update_command_link(
                    static_scenario,
                    old_hq_coord,
                    subordinate_coord,
                    &old_link,
                    false,
                );
            }
            self.unregister_subordinate(old_node_id, subordinate);
        }

        if let Some(new_hq_coord) = Self::field_hq_coord(entities, new_node_id) {
            self.field_hq_subordinates
                .entry(new_node_id.clone())
                .or_default()
                .insert(subordinate.clone());
            if let Some(subordinate_coord) = on_map_coord {
                let new_link = CommandLinkRef {
                    hq_id: new_node_id.clone(),
                    subordinate: subordinate.clone(),
                };
                self.update_command_link(
                    static_scenario,
                    new_hq_coord,
                    subordinate_coord,
                    &new_link,
                    true,
                );
            }
        }
        Ok(())
    }

    /// Resolves the on-map coordinate of `subordinate`, returning `Ok(None)` for `Embarked` units.
    fn on_map_subordinate_coord(
        static_scenario: &StaticScenario,
        entities: &EntityState,
        subordinate: &CommandableEntityRef,
    ) -> Result<Option<HexCoord>, SimError> {
        match subordinate {
            CommandableEntityRef::GroundUnit { id } => {
                let Some(unit) = entities.ground_units.get(id) else {
                    return Ok(None);
                };
                match unit.location {
                    GroundUnitLocation::LandHex { hex } => {
                        Ok(Some(static_scenario.hex_coord(hex)?))
                    }
                    GroundUnitLocation::Embarked { .. } => Ok(None),
                }
            }
            CommandableEntityRef::PortShip { id } => match entities.port_ships.get(id) {
                Some(ship) => Ok(Some(static_scenario.hex_coord(ship.port_hex)?)),
                None => Ok(None),
            },
            CommandableEntityRef::TaskForce { id } => match entities.task_forces.get(id) {
                Some(task_force) => Ok(Some(static_scenario.hex_coord(task_force.sea_hex)?)),
                None => Ok(None),
            },
            CommandableEntityRef::AirWing { id } => match entities.air_wings.get(id) {
                Some(wing) => Ok(Some(static_scenario.hex_coord(wing.airfield_hex)?)),
                None => Ok(None),
            },
        }
    }

    /// Audits `free_unit_slots` are unique, in-bounds, and point strictly to `None` entries.
    fn verify_free_unit_slots(&self) -> Result<BTreeSet<UnitSlot>, SimError> {
        let mut free_slot_set = BTreeSet::new();
        for &slot in &self.free_unit_slots {
            if !free_slot_set.insert(slot) {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "duplicate slot in free_unit_slots",
                ));
            }
            let slot_index = usize::try_from(slot.0).map_err(|_| {
                SimError::new(SimErrorCode::OutOfBounds, "free unit slot out of bounds")
            })?;
            let Some(entry) = self.unit_slots.get(slot_index) else {
                return Err(SimError::new(
                    SimErrorCode::OutOfBounds,
                    "free unit slot lies out of bounds",
                ));
            };
            if entry.is_some() {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "free unit slot points to an occupied slot entry",
                ));
            }
        }
        Ok(free_slot_set)
    }

    /// Audits `hex_ground_occupancy` slots are unique, in-bounds, and map to occupied `unit_slots`.
    fn verify_hex_occupancy_slots(
        &self,
    ) -> Result<(BTreeSet<UnitSlot>, BTreeMap<HexId, UnitId>), SimError> {
        let mut occupied_slots = BTreeSet::new();
        let mut occupancy_map: BTreeMap<HexId, UnitId> = BTreeMap::new();
        for (hex_index, maybe_slot) in self.hex_ground_occupancy.iter().enumerate() {
            let Some(slot) = *maybe_slot else {
                continue;
            };
            if !occupied_slots.insert(slot) {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "duplicate UnitSlot referenced across multiple hexes",
                ));
            }
            let slot_index = usize::try_from(slot.0).map_err(|_| {
                SimError::new(
                    SimErrorCode::OutOfBounds,
                    "occupied unit slot out of bounds",
                )
            })?;
            let Some(Some(unit_id)) = self.unit_slots.get(slot_index) else {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "occupied hex slot points to empty or out-of-bounds unit_slots entry",
                ));
            };
            let hex_id =
                HexId(u32::try_from(hex_index).map_err(|_| {
                    SimError::new(SimErrorCode::OutOfBounds, "hex index exceeds u32")
                })?);
            occupancy_map.insert(hex_id, unit_id.clone());
        }
        Ok((occupied_slots, occupancy_map))
    }

    /// Verifies every entry in `unit_slots` is partitioned strictly between `occupied_slots` and `free_slots`.
    fn verify_unit_slot_partition(
        &self,
        occupied_slots: &BTreeSet<UnitSlot>,
        free_slots: &BTreeSet<UnitSlot>,
    ) -> Result<(), SimError> {
        for (slot_index, entry) in self.unit_slots.iter().enumerate() {
            let slot = UnitSlot(u32::try_from(slot_index).map_err(|_| {
                SimError::new(SimErrorCode::OutOfBounds, "unit slot index exceeds u32")
            })?);
            match entry {
                Some(_) if !occupied_slots.contains(&slot) => {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "orphaned occupied entry in unit_slots",
                    ));
                }
                None if !free_slots.contains(&slot) => {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "leaked empty slot missing from free_unit_slots",
                    ));
                }
                Some(_) | None => {}
            }
        }
        Ok(())
    }

    /// Verifies `occupancy_map` matches canonical `LandHex` ground units in `entities` 1:1.
    fn verify_canonical_land_occupancy(
        entities: &EntityState,
        occupancy_map: &BTreeMap<HexId, UnitId>,
    ) -> Result<(), SimError> {
        let mut expected_occupancy: BTreeMap<HexId, UnitId> = BTreeMap::new();
        for (unit_id, unit) in &entities.ground_units {
            if let GroundUnitLocation::LandHex { hex } = unit.location
                && expected_occupancy.insert(hex, unit_id.clone()).is_some()
            {
                return Err(SimError::new(
                    SimErrorCode::HexOccupied,
                    "multiple primary ground units occupy the same land hex",
                ));
            }
        }
        if *occupancy_map != expected_occupancy {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "hex_ground_occupancy diverges from canonical LandHex ground units",
            ));
        }
        Ok(())
    }

    /// Audits full coherence of occupancy, recycled `UnitSlot`s, `field_hq_subordinates`, and
    /// `dynamic_chunk_index` (including `command_links`) against canonical `entities`.
    pub(crate) fn verify_coherence(
        &self,
        static_scenario: &StaticScenario,
        entities: &EntityState,
    ) -> Result<(), SimError> {
        if self.hex_ground_occupancy.len() != static_scenario.static_hexes().len() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "spatial occupancy vector length mismatches map size",
            ));
        }

        let free_slot_set = self.verify_free_unit_slots()?;
        let (occupied_slots, occupancy_map) = self.verify_hex_occupancy_slots()?;
        self.verify_unit_slot_partition(&occupied_slots, &free_slot_set)?;
        Self::verify_canonical_land_occupancy(entities, &occupancy_map)?;

        // Rebuild canonical expected chunk & subordinate index and require exact equality.
        let expected_index = Self::rebuild(static_scenario, entities)?;
        if self.field_hq_subordinates != expected_index.field_hq_subordinates {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "field_hq_subordinates cache diverges from canonical entity attachments",
            ));
        }
        if self.dynamic_chunk_index != expected_index.dynamic_chunk_index {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "dynamic_chunk_index cache diverges from canonical entity positions and links",
            ));
        }

        Ok(())
    }
}
