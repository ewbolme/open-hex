//! Allowlist view projection builders for [`FowView`], [`TheaterFowSlice`], [`RenderSlice`],
//! [`ObserverView`], Stage 2 frozen chunk buckets, shared entity visibility classification, and
//! live spotted-entity snapshots (`CINV-2`, `CINV-8`, `RSK-069`, `RSK-081`).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sim_core::{
    AirWingId, AirWingState, AttachmentId, CHUNK_SIZE, ChunkId, CombatSupportInput, CommandLinkRef,
    CommandNodeId, CommandNodeKind, CommandNodeState, CommandableEntityRef, ConvoyRouteId,
    FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexCoord, HexId, HexRect,
    MajorPowerId, MajorPowerState, MinorNationState, NationId, PlayableSide, PortShipState,
    PowerEconomyState, ProductionQueueItem, SafeI64, ShipId, SideId, StaticScenario, TaskForceId,
    TaskForceState, UnitId, WeatherState, WeatherZoneId, WorldState,
};

use crate::dto::{
    ActiveAirDirectiveView, CombatSupportView, DetailedAirWingView, DetailedGroundUnitView,
    DetailedPortShipView, DetailedShipView, DetailedTaskForceView, FieldHqView,
    FixedAttachmentView, FowDiplomacyView, FowEconomyView, FowHexView, FowView,
    GroundUnitLocationView, MajorPowerPublicView, MinorNationPublicView, ObserverView,
    PowerEconomyView, ProductionQueueItemView, RenderCommandLinkView, RenderConvoyRouteView,
    RenderHexTile, RenderSlice, RenderSliceChunk, SpottedAirWingView, SpottedFieldHqView,
    SpottedGroundUnitView, SpottedPortShipView, SpottedShipSummaryView, SpottedTaskForceView,
    TheaterFowSlice,
};
use crate::error::{FowError, FowErrorCode};
use crate::visibility::{
    HexVisibility, SideVisibility, for_each_hex_in_radius, is_nation_active_on_side,
    is_non_friendly_active_nation, is_non_friendly_active_power, is_power_active_on_side,
    is_power_on_side, playable_side_for_id,
};
use crate::{DEFAULT_THEATER_AO_MARGIN_HEXES, FIELD_HQ_SENSOR_RANGE, MAX_THEATER_AO_RADIUS};

/// Inclusive-exclusive column and row ranges covered by one in-bounds `16x16` map chunk.
#[derive(Debug, Clone)]
pub(crate) struct ChunkHexBounds {
    /// Clamped column indices (`x`) belonging to this chunk.
    pub(crate) columns: Range<u16>,
    /// Clamped row indices (`y`) belonging to this chunk.
    pub(crate) rows: Range<u16>,
}

/// Computes the clamped in-bounds column and row ranges covered by chunk `(chunk_x, chunk_y)`.
pub(crate) fn chunk_hex_bounds(
    scenario: &StaticScenario,
    chunk_x: u16,
    chunk_y: u16,
) -> ChunkHexBounds {
    let column_start = chunk_x.saturating_mul(CHUNK_SIZE);
    let column_end = column_start
        .saturating_add(CHUNK_SIZE)
        .min(scenario.map_width());
    let row_start = chunk_y.saturating_mul(CHUNK_SIZE);
    let row_end = row_start
        .saturating_add(CHUNK_SIZE)
        .min(scenario.map_height());
    ChunkHexBounds {
        columns: column_start..column_end,
        rows: row_start..row_end,
    }
}

/// Allowlist visibility tier assigned to an entity during projection and chunk hashing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntityVisibilityClass {
    /// Full own-side active or unmasked observer fields are visible.
    Detailed,
    /// Strictly redacted spotted fields are visible on an observed hex.
    Spotted,
    /// Entity is excluded from the projection (inactive owner or unspotted hex).
    Hidden,
}

/// Entity ownership key accepted by [`classify_entity_visibility`].
#[derive(Debug, Clone, Copy)]
pub(crate) enum EntityOwner<'a> {
    /// Entity owned by a major or minor nation (ground units, port ships, task forces, air wings).
    Nation(&'a NationId),
    /// Entity owned directly by a major power (Field HQs and fixed attachments).
    MajorPower(&'a MajorPowerId),
}

/// Classifies an entity into [`EntityVisibilityClass`] for faction (`Some`) or observer (`None`)
/// views so `digest.rs` and `projection.rs` enforce one allowlist visibility rule.
pub(crate) fn classify_entity_visibility(
    world: &WorldState,
    owner: EntityOwner<'_>,
    hex_id: Option<HexId>,
    side_visibility: Option<&SideVisibility>,
) -> EntityVisibilityClass {
    let Some(visibility_mask) = side_visibility else {
        return EntityVisibilityClass::Detailed;
    };
    let viewing_side = visibility_mask.side_id();
    let is_own_active = match owner {
        EntityOwner::Nation(nation) => is_nation_active_on_side(world, nation, viewing_side),
        EntityOwner::MajorPower(power) => is_power_active_on_side(world, power, viewing_side),
    };
    if is_own_active {
        return EntityVisibilityClass::Detailed;
    }
    let is_non_friendly_active = match owner {
        EntityOwner::Nation(nation) => is_non_friendly_active_nation(world, nation, viewing_side),
        EntityOwner::MajorPower(power) => is_non_friendly_active_power(world, power, viewing_side),
    };
    if is_non_friendly_active && hex_id.is_some_and(|hex| visibility_mask.is_visible(hex)) {
        EntityVisibilityClass::Spotted
    } else {
        EntityVisibilityClass::Hidden
    }
}

/// Returns `true` iff an entity is classified as [`EntityVisibilityClass::Spotted`] for
/// `side_visibility`.
fn is_entity_spotted(
    world: &WorldState,
    owner: EntityOwner<'_>,
    hex_id: Option<HexId>,
    side_visibility: &SideVisibility,
) -> bool {
    classify_entity_visibility(world, owner, hex_id, Some(side_visibility))
        == EntityVisibilityClass::Spotted
}

/// Frozen per-chunk entity vectors and command links captured at `begin_stage2` so Stage 2
/// `render_slice` executes strictly in `O(viewport_chunks)` with zero live world reads (`CINV-8`).
#[derive(Debug, Clone)]
pub(crate) struct FrozenChunkBucket {
    pub(crate) chunk_revision: u32,
    pub(crate) detailed_ground_units: Vec<DetailedGroundUnitView>,
    pub(crate) detailed_port_ships: Vec<DetailedPortShipView>,
    pub(crate) detailed_task_forces: Vec<DetailedTaskForceView>,
    pub(crate) detailed_air_wings: Vec<DetailedAirWingView>,
    pub(crate) detailed_field_hqs: Vec<FieldHqView>,
    pub(crate) detailed_fixed_attachments: Vec<FixedAttachmentView>,
    pub(crate) spotted_ground_units: Vec<SpottedGroundUnitView>,
    pub(crate) spotted_port_ships: Vec<SpottedPortShipView>,
    pub(crate) spotted_task_forces: Vec<SpottedTaskForceView>,
    pub(crate) spotted_air_wings: Vec<SpottedAirWingView>,
    pub(crate) spotted_field_hqs: Vec<SpottedFieldHqView>,
    pub(crate) spotted_fixed_attachments: Vec<FixedAttachmentView>,
    pub(crate) command_links: Vec<RenderCommandLinkView>,
}

impl FrozenChunkBucket {
    /// Creates an empty per-chunk bucket stamped with `chunk_revision`.
    fn empty(chunk_revision: u32) -> Self {
        Self {
            chunk_revision,
            detailed_ground_units: Vec::new(),
            detailed_port_ships: Vec::new(),
            detailed_task_forces: Vec::new(),
            detailed_air_wings: Vec::new(),
            detailed_field_hqs: Vec::new(),
            detailed_fixed_attachments: Vec::new(),
            spotted_ground_units: Vec::new(),
            spotted_port_ships: Vec::new(),
            spotted_task_forces: Vec::new(),
            spotted_air_wings: Vec::new(),
            spotted_field_hqs: Vec::new(),
            spotted_fixed_attachments: Vec::new(),
            command_links: Vec::new(),
        }
    }
}

/// Compact snapshot of spotted non-friendly entities used by live Stage 3 `visibility_expanded`
/// diffing without constructing a full [`FowView`] or hashing chunks (`RSK-080`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SpottedEntitySnapshot {
    ground_units: BTreeMap<UnitId, HexId>,
    port_ships: BTreeMap<ShipId, HexId>,
    task_forces: BTreeMap<TaskForceId, (HexId, BTreeSet<ShipId>)>,
    air_wings: BTreeMap<AirWingId, HexId>,
    field_hqs: BTreeMap<CommandNodeId, HexCoord>,
    fixed_attachments: BTreeMap<AttachmentId, HexId>,
}

impl SpottedEntitySnapshot {
    /// Captures all currently spotted non-friendly entities for `side_visibility.side_id()`.
    pub(crate) fn capture(world: &WorldState, side_visibility: &SideVisibility) -> Self {
        let mut snapshot = Self::default();
        snapshot.capture_spotted_forces(world, side_visibility);
        snapshot.capture_spotted_installations(world, side_visibility);
        snapshot
    }

    /// Populates spotted non-friendly ground units, port ships, task forces, and air wings.
    fn capture_spotted_forces(&mut self, world: &WorldState, side_visibility: &SideVisibility) {
        let entities = world.entities();
        for (unit_id, unit) in &entities.ground_units {
            if let GroundUnitLocation::LandHex { hex } = unit.location
                && is_entity_spotted(
                    world,
                    EntityOwner::Nation(&unit.owner_nation),
                    Some(hex),
                    side_visibility,
                )
            {
                self.ground_units.insert(unit_id.clone(), hex);
            }
        }
        for (ship_id, ship) in &entities.port_ships {
            if is_entity_spotted(
                world,
                EntityOwner::Nation(&ship.owner_nation),
                Some(ship.port_hex),
                side_visibility,
            ) {
                self.port_ships.insert(ship_id.clone(), ship.port_hex);
            }
        }
        for (task_force_id, task_force) in &entities.task_forces {
            if is_entity_spotted(
                world,
                EntityOwner::Nation(&task_force.owner_nation),
                Some(task_force.sea_hex),
                side_visibility,
            ) {
                let ship_ids = task_force.ships.keys().cloned().collect();
                self.task_forces
                    .insert(task_force_id.clone(), (task_force.sea_hex, ship_ids));
            }
        }
        for (air_wing_id, air_wing) in &entities.air_wings {
            if is_entity_spotted(
                world,
                EntityOwner::Nation(&air_wing.owner_nation),
                Some(air_wing.airfield_hex),
                side_visibility,
            ) {
                self.air_wings
                    .insert(air_wing_id.clone(), air_wing.airfield_hex);
            }
        }
    }

    /// Populates spotted non-friendly on-map Field HQs and fixed attachments.
    fn capture_spotted_installations(
        &mut self,
        world: &WorldState,
        side_visibility: &SideVisibility,
    ) {
        let scenario = world.static_scenario();
        let entities = world.entities();
        for (node_id, node) in &entities.command_nodes {
            if let CommandNodeKind::FieldHq { hex } = node.kind
                && is_entity_spotted(
                    world,
                    EntityOwner::MajorPower(&node.major_power_id),
                    scenario.hex_id(hex).ok(),
                    side_visibility,
                )
            {
                self.field_hqs.insert(node_id.clone(), hex);
            }
        }
        for (attachment_id, attachment) in &entities.fixed_attachments {
            if is_entity_spotted(
                world,
                EntityOwner::MajorPower(&attachment.owner_power),
                Some(attachment.hex),
                side_visibility,
            ) {
                self.fixed_attachments
                    .insert(attachment_id.clone(), attachment.hex);
            }
        }
    }

    /// Returns `true` iff `self` contains any newly spotted or newly relocated non-friendly entity
    /// not identically present in `previous`.
    pub(crate) fn has_new_spotted_over(&self, previous: &Self) -> bool {
        self.ground_units
            .iter()
            .any(|(unit_id, hex)| previous.ground_units.get(unit_id) != Some(hex))
            || self
                .port_ships
                .iter()
                .any(|(ship_id, hex)| previous.port_ships.get(ship_id) != Some(hex))
            || self
                .task_forces
                .iter()
                .any(|(task_force_id, task_force_summary)| {
                    previous.task_forces.get(task_force_id) != Some(task_force_summary)
                })
            || self
                .air_wings
                .iter()
                .any(|(air_wing_id, hex)| previous.air_wings.get(air_wing_id) != Some(hex))
            || self
                .field_hqs
                .iter()
                .any(|(node_id, coord)| previous.field_hqs.get(node_id) != Some(coord))
            || self.fixed_attachments.iter().any(|(attachment_id, hex)| {
                previous.fixed_attachments.get(attachment_id) != Some(hex)
            })
    }
}

/// Converts a `sim_core` hex identifier to a [`HexCoord`], mapping bounds errors to [`FowError`].
fn resolve_hex_coord(scenario: &StaticScenario, hex_id: HexId) -> Result<HexCoord, FowError> {
    scenario.hex_coord(hex_id).map_err(|_| {
        FowError::new(
            FowErrorCode::SimCoreError,
            "world state contained out-of-bounds hex identifier",
        )
    })
}

/// Wraps an authoritative economy `i64` into [`SafeI64`], failing closed on unsafe integer bounds.
fn wrap_safe_i64(amount: i64) -> Result<SafeI64, FowError> {
    SafeI64::new(amount).map_err(|_| {
        FowError::new(
            FowErrorCode::IntegerOverflow,
            "economy integer exceeded JSON-safe 53-bit integer bounds",
        )
    })
}

/// Filters `source` entries by `predicate` and projects each retained entry into a new `BTreeMap`.
fn project_filtered_map<Key, SourceValue, ProjectedValue>(
    source: &BTreeMap<Key, SourceValue>,
    mut predicate: impl FnMut(&Key, &SourceValue) -> bool,
    mut project: impl FnMut(&Key, &SourceValue) -> Result<ProjectedValue, FowError>,
) -> Result<BTreeMap<Key, ProjectedValue>, FowError>
where
    Key: Ord + Clone,
{
    let mut projected = BTreeMap::new();
    for (key, item) in source {
        if predicate(key, item) {
            projected.insert(key.clone(), project(key, item)?);
        }
    }
    Ok(projected)
}

/// Projects a [`GroundUnitState`] into a detailed allowlist view.
pub(crate) fn to_detailed_ground_unit(
    scenario: &StaticScenario,
    unit_id: &UnitId,
    unit: &GroundUnitState,
) -> Result<DetailedGroundUnitView, FowError> {
    let location = match &unit.location {
        GroundUnitLocation::LandHex { hex } => GroundUnitLocationView::LandHex {
            coord: resolve_hex_coord(scenario, *hex)?,
        },
        GroundUnitLocation::Embarked { task_force_id } => GroundUnitLocationView::Embarked {
            task_force_id: task_force_id.clone(),
        },
    };
    Ok(DetailedGroundUnitView {
        unit_id: unit_id.clone(),
        unit_type_id: unit.unit_type_id.clone(),
        owner_nation: unit.owner_nation.clone(),
        command_node_id: unit.command_node_id.clone(),
        location,
        strength_bps: unit.strength_bps,
        veterancy_xp: unit.veterancy.get(),
        veterancy_tier: unit.veterancy.tier(),
        entrenchment: unit.entrenchment,
        movement_points_remaining: unit.movement_points_remaining,
        has_acted: unit.has_acted,
        refit_tier: unit.refit_tier,
    })
}

/// Projects a [`PortShipState`] into a detailed allowlist view.
pub(crate) fn to_detailed_port_ship(
    scenario: &StaticScenario,
    ship_id: &ShipId,
    ship: &PortShipState,
) -> Result<DetailedPortShipView, FowError> {
    Ok(DetailedPortShipView {
        ship_id: ship_id.clone(),
        unit_type_id: ship.unit_type_id.clone(),
        owner_nation: ship.owner_nation.clone(),
        command_node_id: ship.command_node_id.clone(),
        port_hex: resolve_hex_coord(scenario, ship.port_hex)?,
        hp_bps: ship.hp_bps,
        veterancy_xp: ship.veterancy.get(),
        veterancy_tier: ship.veterancy.tier(),
        refit_tier: ship.refit_tier,
    })
}

/// Projects a [`TaskForceState`] into a detailed allowlist view with ships sorted by `ship_id`.
pub(crate) fn to_detailed_task_force(
    scenario: &StaticScenario,
    task_force_id: &TaskForceId,
    task_force: &TaskForceState,
) -> Result<DetailedTaskForceView, FowError> {
    let ships = task_force
        .ships
        .iter()
        .map(|(ship_id, ship)| DetailedShipView {
            ship_id: ship_id.clone(),
            unit_type_id: ship.unit_type_id.clone(),
            owner_nation: ship.owner_nation.clone(),
            hp_bps: ship.hp_bps,
            veterancy_xp: ship.veterancy.get(),
            veterancy_tier: ship.veterancy.tier(),
            refit_tier: ship.refit_tier,
        })
        .collect();
    Ok(DetailedTaskForceView {
        task_force_id: task_force_id.clone(),
        owner_nation: task_force.owner_nation.clone(),
        command_node_id: task_force.command_node_id.clone(),
        sea_hex: resolve_hex_coord(scenario, task_force.sea_hex)?,
        ships,
        embarked_ground_units: task_force.embarked_ground_units.clone(),
        convoy_mission: task_force.convoy_mission.clone(),
        movement_points_remaining: task_force.movement_points_remaining,
        has_acted: task_force.has_acted,
    })
}

/// Projects an [`AirWingState`] into a detailed allowlist view.
pub(crate) fn to_detailed_air_wing(
    scenario: &StaticScenario,
    air_wing_id: &AirWingId,
    air_wing: &AirWingState,
) -> Result<DetailedAirWingView, FowError> {
    let directive = match &air_wing.directive {
        Some(active_directive) => Some(ActiveAirDirectiveView {
            directive: active_directive.directive,
            target_hex: resolve_hex_coord(scenario, active_directive.target_hex)?,
            radius_hexes: active_directive.radius_hexes,
        }),
        None => None,
    };
    Ok(DetailedAirWingView {
        air_wing_id: air_wing_id.clone(),
        unit_type_id: air_wing.unit_type_id.clone(),
        owner_nation: air_wing.owner_nation.clone(),
        command_node_id: air_wing.command_node_id.clone(),
        airfield_hex: resolve_hex_coord(scenario, air_wing.airfield_hex)?,
        strength_bps: air_wing.strength_bps,
        veterancy_xp: air_wing.veterancy.get(),
        veterancy_tier: air_wing.veterancy.tier(),
        refit_tier: air_wing.refit_tier,
        directive,
        has_acted: air_wing.has_acted,
    })
}

/// Projects an on-map `FieldHq` [`CommandNodeState`] into a detailed [`FieldHqView`].
fn to_field_hq_view(node_id: &CommandNodeId, node: &CommandNodeState) -> Option<FieldHqView> {
    let CommandNodeKind::FieldHq { hex } = node.kind else {
        return None;
    };
    let parent = node.parent.clone()?;
    Some(FieldHqView {
        command_node_id: node_id.clone(),
        major_power_id: node.major_power_id.clone(),
        parent,
        hex,
    })
}

/// Projects a [`FixedAttachmentState`] into a [`FixedAttachmentView`].
pub(crate) fn to_fixed_attachment_view(
    scenario: &StaticScenario,
    attachment: &FixedAttachmentState,
) -> Result<FixedAttachmentView, FowError> {
    Ok(FixedAttachmentView {
        id: attachment.id.clone(),
        owner_power: attachment.owner_power.clone(),
        hex: resolve_hex_coord(scenario, attachment.hex)?,
        fort_bonus: attachment.fort_bonus,
        aa_rating: attachment.aa_rating,
        coastal_battery: attachment.coastal_battery,
    })
}

/// Projects a land-deployed [`GroundUnitState`] into a redacted [`SpottedGroundUnitView`].
pub(crate) fn to_spotted_ground_unit(
    scenario: &StaticScenario,
    unit_id: &UnitId,
    unit: &GroundUnitState,
) -> Result<Option<SpottedGroundUnitView>, FowError> {
    let GroundUnitLocation::LandHex { hex } = unit.location else {
        return Ok(None);
    };
    Ok(Some(SpottedGroundUnitView {
        unit_id: unit_id.clone(),
        unit_type_id: unit.unit_type_id.clone(),
        owner_nation: unit.owner_nation.clone(),
        hex: resolve_hex_coord(scenario, hex)?,
        strength_bps: unit.strength_bps,
        entrenchment: unit.entrenchment,
    }))
}

/// Projects a [`PortShipState`] into a redacted [`SpottedPortShipView`].
fn to_spotted_port_ship(
    scenario: &StaticScenario,
    ship_id: &ShipId,
    ship: &PortShipState,
) -> Result<SpottedPortShipView, FowError> {
    Ok(SpottedPortShipView {
        ship_id: ship_id.clone(),
        unit_type_id: ship.unit_type_id.clone(),
        owner_nation: ship.owner_nation.clone(),
        port_hex: resolve_hex_coord(scenario, ship.port_hex)?,
        hp_bps: ship.hp_bps,
    })
}

/// Projects a [`TaskForceState`] into a redacted [`SpottedTaskForceView`] excluding cargo and missions.
pub(crate) fn to_spotted_task_force(
    scenario: &StaticScenario,
    task_force_id: &TaskForceId,
    task_force: &TaskForceState,
) -> Result<SpottedTaskForceView, FowError> {
    let ships: Vec<SpottedShipSummaryView> = task_force
        .ships
        .iter()
        .map(|(ship_id, ship)| SpottedShipSummaryView {
            ship_id: ship_id.clone(),
            unit_type_id: ship.unit_type_id.clone(),
            owner_nation: ship.owner_nation.clone(),
            hp_bps: ship.hp_bps,
        })
        .collect();
    let ship_count = u16::try_from(ships.len()).unwrap_or(u16::MAX);
    Ok(SpottedTaskForceView {
        task_force_id: task_force_id.clone(),
        owner_nation: task_force.owner_nation.clone(),
        sea_hex: resolve_hex_coord(scenario, task_force.sea_hex)?,
        ship_count,
        ships,
    })
}

/// Projects an [`AirWingState`] into a redacted [`SpottedAirWingView`].
fn to_spotted_air_wing(
    scenario: &StaticScenario,
    air_wing_id: &AirWingId,
    air_wing: &AirWingState,
) -> Result<SpottedAirWingView, FowError> {
    Ok(SpottedAirWingView {
        air_wing_id: air_wing_id.clone(),
        unit_type_id: air_wing.unit_type_id.clone(),
        owner_nation: air_wing.owner_nation.clone(),
        airfield_hex: resolve_hex_coord(scenario, air_wing.airfield_hex)?,
        strength_bps: air_wing.strength_bps,
    })
}

/// Projects an on-map `FieldHq` [`CommandNodeState`] into a redacted [`SpottedFieldHqView`].
fn to_spotted_field_hq(
    node_id: &CommandNodeId,
    node: &CommandNodeState,
) -> Option<SpottedFieldHqView> {
    let CommandNodeKind::FieldHq { hex } = node.kind else {
        return None;
    };
    Some(SpottedFieldHqView {
        command_node_id: node_id.clone(),
        major_power_id: node.major_power_id.clone(),
        hex,
    })
}

/// Projects a [`CombatSupportInput`] into a [`CombatSupportView`].
fn to_combat_support_view(
    scenario: &StaticScenario,
    support: &CombatSupportInput,
) -> Result<CombatSupportView, FowError> {
    Ok(CombatSupportView {
        target_hex: resolve_hex_coord(scenario, support.target_hex)?,
        attacker_side: support.attacker_side,
        cas_attack_bonus_bps: support.cas_attack_bonus_bps,
        cas_defense_penalty_bps: support.cas_defense_penalty_bps,
        shore_bombardment_attack_bonus_bps: support.shore_bombardment_attack_bonus_bps,
        shore_bombardment_defense_penalty_bps: support.shore_bombardment_defense_penalty_bps,
        supporting_air_wings: support.supporting_air_wings.clone(),
        supporting_task_forces: support.supporting_task_forces.clone(),
    })
}

/// Projects a [`PowerEconomyState`] into a [`PowerEconomyView`] wrapping all 64-bit quantities in
/// [`SafeI64`].
fn to_power_economy_view(economy_state: &PowerEconomyState) -> Result<PowerEconomyView, FowError> {
    let mut materials = BTreeMap::new();
    for (material_id, &quantity) in &economy_state.materials {
        materials.insert(material_id.clone(), wrap_safe_i64(quantity)?);
    }
    Ok(PowerEconomyView {
        materials,
        fuel: wrap_safe_i64(economy_state.fuel)?,
        manpower: wrap_safe_i64(economy_state.manpower)?,
        available_ic: wrap_safe_i64(economy_state.available_ic)?,
        last_ic_headroom_bps: economy_state.last_ic_headroom_bps,
    })
}

/// Projects a [`ProductionQueueItem`] into a [`ProductionQueueItemView`].
fn to_production_queue_item_view(
    scenario: &StaticScenario,
    item: &ProductionQueueItem,
) -> Result<ProductionQueueItemView, FowError> {
    Ok(ProductionQueueItemView {
        unit_type_id: item.unit_type_id.clone(),
        target_hex: resolve_hex_coord(scenario, item.target_hex)?,
        command_node_id: item.command_node_id.clone(),
        owner_nation: item.owner_nation.clone(),
        remaining_ic: wrap_safe_i64(item.remaining_ic)?,
        total_ic: wrap_safe_i64(item.total_ic)?,
    })
}

/// Projects one major power's diplomatic state, exposing morale and mobilization strictly to own
/// side or unmasked observer views.
fn project_major_power_view(
    scenario: &StaticScenario,
    power: &MajorPowerState,
    viewing_side: Option<&SideId>,
) -> Result<MajorPowerPublicView, FowError> {
    let include_private = viewing_side.is_none_or(|side| &power.side_id == side);
    Ok(MajorPowerPublicView {
        side_id: power.side_id.clone(),
        belligerent: power.belligerent,
        capitulated: power.capitulated,
        capital_hex: resolve_hex_coord(scenario, power.capital_hex)?,
        morale_bps: include_private.then_some(power.morale_bps),
        mobilization_bps: include_private.then_some(power.mobilization_bps),
    })
}

/// Projects one minor nation's diplomatic state, gating private command and morale fields to own
/// side or unmasked observer views.
fn project_minor_nation_view(
    scenario: &StaticScenario,
    minor: &MinorNationState,
    viewing_side: Option<&SideId>,
) -> Result<MinorNationPublicView, FowError> {
    let include_private = viewing_side.is_none_or(|side| &minor.side_id == side);
    Ok(MinorNationPublicView {
        side_id: minor.side_id.clone(),
        controlling_major_power: minor.controlling_major_power.clone(),
        default_command_node_id: if include_private {
            minor.default_command_node_id.clone()
        } else {
            None
        },
        belligerent: minor.belligerent,
        capitulated: minor.capitulated,
        spawned: minor.spawned,
        alignment: minor.alignment,
        capital_hex: resolve_hex_coord(scenario, minor.capital_hex)?,
        morale_bps: include_private.then_some(minor.morale_bps),
        mobilization_bps: include_private.then_some(minor.mobilization_bps),
    })
}

/// Projects allowlisted diplomacy for either a faction (`Some(side)`) or unmasked observer (`None`).
pub(crate) fn build_diplomacy_view(
    world: &WorldState,
    viewing_side: Option<&SideId>,
) -> Result<FowDiplomacyView, FowError> {
    let scenario = world.static_scenario();
    let diplomacy = world.diplomacy_weather();

    let major_powers = project_filtered_map(
        &diplomacy.major_powers,
        |_, _| true,
        |_, power| project_major_power_view(scenario, power, viewing_side),
    )?;
    let minor_nations = project_filtered_map(
        &diplomacy.minor_nations,
        |_, _| true,
        |_, minor| project_minor_nation_view(scenario, minor, viewing_side),
    )?;
    let pending_decisions = project_filtered_map(
        &diplomacy.pending_decisions,
        |_, power_id| viewing_side.is_none_or(|side| is_power_on_side(world, power_id, side)),
        |_, power_id| Ok(power_id.clone()),
    )?;

    Ok(FowDiplomacyView {
        major_powers,
        minor_nations,
        pending_decisions,
    })
}

/// Projects allowlisted economy for either a faction (`Some(side)`) or unmasked observer (`None`).
pub(crate) fn build_economy_view(
    world: &WorldState,
    viewing_side: Option<&SideId>,
) -> Result<FowEconomyView, FowError> {
    let scenario = world.static_scenario();
    let economy = world.economy();
    let include_power = |power_id: &MajorPowerId| {
        viewing_side.is_none_or(|side| is_power_on_side(world, power_id, side))
    };

    let stockpiles = project_filtered_map(
        &economy.stockpiles,
        |power_id, _| include_power(power_id),
        |_, economy_state| to_power_economy_view(economy_state),
    )?;
    let unlocked_tech_tier = project_filtered_map(
        &economy.unlocked_tech_tier,
        |power_id, _| include_power(power_id),
        |_, tracks| Ok(tracks.clone()),
    )?;
    let tech_progress_ic = project_filtered_map(
        &economy.tech_progress_ic,
        |power_id, _| include_power(power_id),
        |_, tracks| {
            project_filtered_map(tracks, |_, _| true, |_, &progress| wrap_safe_i64(progress))
        },
    )?;
    let production_queue = project_filtered_map(
        &economy.production_queue,
        |power_id, _| include_power(power_id),
        |_, queue| {
            let mut projected_queue = Vec::with_capacity(queue.len());
            for item in queue {
                projected_queue.push(to_production_queue_item_view(scenario, item)?);
            }
            Ok(projected_queue)
        },
    )?;
    let convoy_interdiction_bps = project_filtered_map(
        &economy.convoy_interdiction_bps,
        |route_id, _| {
            viewing_side.is_none_or(|side| {
                scenario
                    .convoy_routes()
                    .get(route_id)
                    .is_some_and(|route| is_power_on_side(world, &route.sender, side))
            })
        },
        |_, &interdiction_bps| Ok(interdiction_bps),
    )?;

    Ok(FowEconomyView {
        stockpiles,
        unlocked_tech_tier,
        tech_progress_ic,
        production_queue,
        convoy_interdiction_bps,
    })
}

/// Projects allowlisted combat support for either a faction (`Some(side)`) or observer (`None`).
fn build_combat_support_view(
    world: &WorldState,
    viewing_side: Option<&SideId>,
) -> Result<Option<CombatSupportView>, FowError> {
    let Some(support) = world.turn_meta().combat_support.as_ref() else {
        return Ok(None);
    };
    let include = viewing_side
        .is_none_or(|side| playable_side_for_id(world, side) == Some(support.attacker_side));
    if include {
        Ok(Some(to_combat_support_view(
            world.static_scenario(),
            support,
        )?))
    } else {
        Ok(None)
    }
}

/// Projects a single hex into an allowlisted [`FowHexView`] for `viewing_side` (`Some` faction,
/// `None` unmasked observer).
pub(crate) fn project_fow_hex(
    world: &WorldState,
    hex_id: HexId,
    hex_visibility: HexVisibility,
    viewing_side: Option<&SideId>,
) -> Result<FowHexView, FowError> {
    let scenario = world.static_scenario();
    let coord = resolve_hex_coord(scenario, hex_id)?;
    let dynamic_hex = world.hex_dynamic(hex_id).map_err(|_| {
        FowError::new(
            FowErrorCode::SimCoreError,
            "hex dynamic state missing for in-bounds hex",
        )
    })?;
    let owner = match dynamic_hex.owner {
        Some(slot) => Some(
            scenario
                .nation_for_slot(slot)
                .map_err(|_| {
                    FowError::new(
                        FowErrorCode::SimCoreError,
                        "hex owner slot missing from nation table",
                    )
                })?
                .clone(),
        ),
        None => None,
    };

    let is_observer = viewing_side.is_none();
    let side_is_own_active = viewing_side.is_some_and(|side| {
        owner
            .as_ref()
            .is_some_and(|nation| is_nation_active_on_side(world, nation, side))
    });
    let effective_visibility = if is_observer {
        HexVisibility::Persistent
    } else {
        hex_visibility
    };
    let show_supply = is_observer || side_is_own_active;
    let show_visible_fields = is_observer || side_is_own_active || hex_visibility.is_visible();

    Ok(FowHexView {
        hex_id,
        coord,
        visibility: effective_visibility,
        owner,
        supply_level: show_supply.then_some(dynamic_hex.supply_level),
        infra_damage: show_visible_fields.then_some(dynamic_hex.infra_damage),
        air_interdiction: show_visible_fields.then_some(dynamic_hex.air_interdiction),
        fort_level: show_visible_fields.then_some(dynamic_hex.fort_level),
        civilian_factories: show_visible_fields.then_some(dynamic_hex.civilian_factories),
        military_factories: show_visible_fields.then_some(dynamic_hex.military_factories),
        mine_developed: show_visible_fields.then_some(dynamic_hex.mine_developed),
    })
}

/// Projects friendly active command nodes and entity maps for a viewing side.
pub(crate) struct FriendlyEntitiesProjection {
    pub(crate) command_nodes: BTreeMap<CommandNodeId, CommandNodeState>,
    pub(crate) ground_units: BTreeMap<UnitId, DetailedGroundUnitView>,
    pub(crate) port_ships: BTreeMap<ShipId, DetailedPortShipView>,
    pub(crate) task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>,
    pub(crate) air_wings: BTreeMap<AirWingId, DetailedAirWingView>,
    pub(crate) fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
}

/// Projected redacted spotted non-friendly entity maps shared by [`FowView`] and [`TheaterFowSlice`].
struct SpottedEntitiesProjection {
    ground_units: BTreeMap<UnitId, SpottedGroundUnitView>,
    port_ships: BTreeMap<ShipId, SpottedPortShipView>,
    task_forces: BTreeMap<TaskForceId, SpottedTaskForceView>,
    air_wings: BTreeMap<AirWingId, SpottedAirWingView>,
    field_hqs: BTreeMap<CommandNodeId, SpottedFieldHqView>,
    fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
}

/// Builds all friendly active entity maps for `side` (`side_id == side && spawned && !capitulated`).
pub(crate) fn build_friendly_entities(
    world: &WorldState,
    side: &SideId,
) -> Result<FriendlyEntitiesProjection, FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();

    let command_nodes = project_filtered_map(
        &entities.command_nodes,
        |_, node| is_power_active_on_side(world, &node.major_power_id, side),
        |_, node| Ok(node.clone()),
    )?;
    let ground_units = project_filtered_map(
        &entities.ground_units,
        |_, unit| is_nation_active_on_side(world, &unit.owner_nation, side),
        |unit_id, unit| to_detailed_ground_unit(scenario, unit_id, unit),
    )?;
    let port_ships = project_filtered_map(
        &entities.port_ships,
        |_, ship| is_nation_active_on_side(world, &ship.owner_nation, side),
        |ship_id, ship| to_detailed_port_ship(scenario, ship_id, ship),
    )?;
    let task_forces = project_filtered_map(
        &entities.task_forces,
        |_, task_force| is_nation_active_on_side(world, &task_force.owner_nation, side),
        |task_force_id, task_force| to_detailed_task_force(scenario, task_force_id, task_force),
    )?;
    let air_wings = project_filtered_map(
        &entities.air_wings,
        |_, air_wing| is_nation_active_on_side(world, &air_wing.owner_nation, side),
        |air_wing_id, air_wing| to_detailed_air_wing(scenario, air_wing_id, air_wing),
    )?;
    let fixed_attachments = project_filtered_map(
        &entities.fixed_attachments,
        |_, attachment| is_power_active_on_side(world, &attachment.owner_power, side),
        |_, attachment| to_fixed_attachment_view(scenario, attachment),
    )?;

    Ok(FriendlyEntitiesProjection {
        command_nodes,
        ground_units,
        port_ships,
        task_forces,
        air_wings,
        fixed_attachments,
    })
}

/// Projects sparse allowlisted hexes for `side_visibility` (eliding unowned `Unseen` hexes).
fn project_sparse_fow_hexes(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> Result<Vec<FowHexView>, FowError> {
    let scenario = world.static_scenario();
    let viewing_side = side_visibility.side_id();
    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    let mut hexes = Vec::new();
    for raw_hex_id in 0..total_hexes {
        let hex_id = HexId(raw_hex_id);
        let hex_visibility = side_visibility.visibility_of(hex_id);
        let has_owner = world
            .hex_dynamic(hex_id)
            .ok()
            .and_then(|dynamic_hex| dynamic_hex.owner)
            .is_some();
        if hex_visibility != HexVisibility::Unseen || has_owner {
            hexes.push(project_fow_hex(
                world,
                hex_id,
                hex_visibility,
                Some(viewing_side),
            )?);
        }
    }
    Ok(hexes)
}

/// Projects all spotted non-friendly land-deployed ground units for `side_visibility`.
fn project_spotted_ground_units(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> Result<BTreeMap<UnitId, SpottedGroundUnitView>, FowError> {
    let scenario = world.static_scenario();
    let mut spotted_ground_units = BTreeMap::new();
    for (unit_id, unit) in &world.entities().ground_units {
        if let GroundUnitLocation::LandHex { hex } = unit.location
            && is_entity_spotted(
                world,
                EntityOwner::Nation(&unit.owner_nation),
                Some(hex),
                side_visibility,
            )
            && let Some(spotted) = to_spotted_ground_unit(scenario, unit_id, unit)?
        {
            spotted_ground_units.insert(unit_id.clone(), spotted);
        }
    }
    Ok(spotted_ground_units)
}

/// Projects all spotted non-friendly port ships for `side_visibility`.
fn project_spotted_port_ships(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> Result<BTreeMap<ShipId, SpottedPortShipView>, FowError> {
    let scenario = world.static_scenario();
    project_filtered_map(
        &world.entities().port_ships,
        |_, ship| {
            is_entity_spotted(
                world,
                EntityOwner::Nation(&ship.owner_nation),
                Some(ship.port_hex),
                side_visibility,
            )
        },
        |ship_id, ship| to_spotted_port_ship(scenario, ship_id, ship),
    )
}

/// Projects all spotted non-friendly sea task forces for `side_visibility`.
fn project_spotted_task_forces(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> Result<BTreeMap<TaskForceId, SpottedTaskForceView>, FowError> {
    let scenario = world.static_scenario();
    project_filtered_map(
        &world.entities().task_forces,
        |_, task_force| {
            is_entity_spotted(
                world,
                EntityOwner::Nation(&task_force.owner_nation),
                Some(task_force.sea_hex),
                side_visibility,
            )
        },
        |task_force_id, task_force| to_spotted_task_force(scenario, task_force_id, task_force),
    )
}

/// Projects all spotted non-friendly air wings for `side_visibility`.
fn project_spotted_air_wings(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> Result<BTreeMap<AirWingId, SpottedAirWingView>, FowError> {
    let scenario = world.static_scenario();
    project_filtered_map(
        &world.entities().air_wings,
        |_, air_wing| {
            is_entity_spotted(
                world,
                EntityOwner::Nation(&air_wing.owner_nation),
                Some(air_wing.airfield_hex),
                side_visibility,
            )
        },
        |air_wing_id, air_wing| to_spotted_air_wing(scenario, air_wing_id, air_wing),
    )
}

/// Projects all spotted non-friendly on-map Field HQs for `side_visibility`.
fn project_spotted_field_hqs(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> BTreeMap<CommandNodeId, SpottedFieldHqView> {
    let scenario = world.static_scenario();
    let mut spotted_field_hqs = BTreeMap::new();
    for (node_id, node) in &world.entities().command_nodes {
        if let CommandNodeKind::FieldHq { hex } = node.kind
            && is_entity_spotted(
                world,
                EntityOwner::MajorPower(&node.major_power_id),
                scenario.hex_id(hex).ok(),
                side_visibility,
            )
            && let Some(spotted) = to_spotted_field_hq(node_id, node)
        {
            spotted_field_hqs.insert(node_id.clone(), spotted);
        }
    }
    spotted_field_hqs
}

/// Projects all spotted non-friendly fixed attachments for `side_visibility`.
fn project_spotted_fixed_attachments(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> Result<BTreeMap<AttachmentId, FixedAttachmentView>, FowError> {
    let scenario = world.static_scenario();
    project_filtered_map(
        &world.entities().fixed_attachments,
        |_, attachment| {
            is_entity_spotted(
                world,
                EntityOwner::MajorPower(&attachment.owner_power),
                Some(attachment.hex),
                side_visibility,
            )
        },
        |_, attachment| to_fixed_attachment_view(scenario, attachment),
    )
}

/// Projects all six redacted spotted non-friendly entity categories for `side_visibility`.
fn build_spotted_entities(
    world: &WorldState,
    side_visibility: &SideVisibility,
) -> Result<SpottedEntitiesProjection, FowError> {
    Ok(SpottedEntitiesProjection {
        ground_units: project_spotted_ground_units(world, side_visibility)?,
        port_ships: project_spotted_port_ships(world, side_visibility)?,
        task_forces: project_spotted_task_forces(world, side_visibility)?,
        air_wings: project_spotted_air_wings(world, side_visibility)?,
        field_hqs: project_spotted_field_hqs(world, side_visibility),
        fixed_attachments: project_spotted_fixed_attachments(world, side_visibility)?,
    })
}

/// Builds a full-map allowlist [`FowView`] for `side_visibility.side_id()` stamped with
/// `state_revision`.
pub(crate) fn build_fow_view(
    world: &WorldState,
    side_visibility: &SideVisibility,
    state_revision: u32,
) -> Result<FowView, FowError> {
    let scenario = world.static_scenario();
    let viewing_side = side_visibility.side_id();
    let turn_metadata = world.turn_meta();

    let hexes = project_sparse_fow_hexes(world, side_visibility)?;
    let friendly = build_friendly_entities(world, viewing_side)?;
    let spotted = build_spotted_entities(world, side_visibility)?;

    Ok(FowView {
        viewing_side: viewing_side.clone(),
        turn: turn_metadata.turn,
        active_side: turn_metadata.active_side,
        active_power: turn_metadata.active_power.clone(),
        victor: turn_metadata.victor,
        state_revision,
        map_width: scenario.map_width(),
        map_height: scenario.map_height(),
        weather_zones: world.diplomacy_weather().weather_zones.clone(),
        diplomacy: build_diplomacy_view(world, Some(viewing_side))?,
        economy: build_economy_view(world, Some(viewing_side))?,
        combat_support: build_combat_support_view(world, Some(viewing_side))?,
        hexes,
        friendly_command_nodes: friendly.command_nodes,
        friendly_ground_units: friendly.ground_units,
        friendly_port_ships: friendly.port_ships,
        friendly_task_forces: friendly.task_forces,
        friendly_air_wings: friendly.air_wings,
        friendly_fixed_attachments: friendly.fixed_attachments,
        spotted_ground_units: spotted.ground_units,
        spotted_port_ships: spotted.port_ships,
        spotted_task_forces: spotted.task_forces,
        spotted_air_wings: spotted.air_wings,
        spotted_field_hqs: spotted.field_hqs,
        spotted_fixed_attachments: spotted.fixed_attachments,
    })
}

/// Projects every in-bounds map hex in ascending `HexId` order for unmasked [`ObserverView`].
fn project_observer_hexes(world: &WorldState) -> Result<Vec<FowHexView>, FowError> {
    let scenario = world.static_scenario();
    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    let mut hexes = Vec::with_capacity(usize::try_from(total_hexes).unwrap_or(0));
    for raw_hex_id in 0..total_hexes {
        hexes.push(project_fow_hex(
            world,
            HexId(raw_hex_id),
            HexVisibility::Persistent,
            None,
        )?);
    }
    Ok(hexes)
}

/// Builds a full-map unmasked [`ObserverView`] stamped with `state_revision`.
pub(crate) fn build_observer_view(
    world: &WorldState,
    state_revision: u32,
) -> Result<ObserverView, FowError> {
    let scenario = world.static_scenario();
    let turn_metadata = world.turn_meta();
    let entities = world.entities();

    let hexes = project_observer_hexes(world)?;
    let ground_units = project_filtered_map(
        &entities.ground_units,
        |_, _| true,
        |unit_id, unit| to_detailed_ground_unit(scenario, unit_id, unit),
    )?;
    let port_ships = project_filtered_map(
        &entities.port_ships,
        |_, _| true,
        |ship_id, ship| to_detailed_port_ship(scenario, ship_id, ship),
    )?;
    let task_forces = project_filtered_map(
        &entities.task_forces,
        |_, _| true,
        |task_force_id, task_force| to_detailed_task_force(scenario, task_force_id, task_force),
    )?;
    let air_wings = project_filtered_map(
        &entities.air_wings,
        |_, _| true,
        |air_wing_id, air_wing| to_detailed_air_wing(scenario, air_wing_id, air_wing),
    )?;
    let fixed_attachments = project_filtered_map(
        &entities.fixed_attachments,
        |_, _| true,
        |_, attachment| to_fixed_attachment_view(scenario, attachment),
    )?;

    Ok(ObserverView {
        turn: turn_metadata.turn,
        active_side: turn_metadata.active_side,
        active_power: turn_metadata.active_power.clone(),
        victor: turn_metadata.victor,
        state_revision,
        map_width: scenario.map_width(),
        map_height: scenario.map_height(),
        weather_zones: world.diplomacy_weather().weather_zones.clone(),
        diplomacy: build_diplomacy_view(world, None)?,
        fired_one_shot_events: world.diplomacy_weather().fired_one_shot_events.clone(),
        decision_flags: world.diplomacy_weather().decision_flags.clone(),
        economy: build_economy_view(world, None)?,
        combat_support: build_combat_support_view(world, None)?,
        hexes,
        command_nodes: entities.command_nodes.clone(),
        ground_units,
        port_ships,
        task_forces,
        air_wings,
        fixed_attachments,
    })
}

/// Validates steps 3–6 of [`TheaterFowSlice`] authorization precedence (`§2.4 #5`) against
/// extracted major-power and theater-command-node fields.
fn validate_theater_scope_fields(
    power_fields: Option<(&SideId, bool)>,
    node_fields: Option<(&MajorPowerId, &CommandNodeKind)>,
    side: &SideId,
    major_power_id: &MajorPowerId,
) -> Result<(), FowError> {
    let (power_side_id, power_capitulated) = power_fields.ok_or_else(|| {
        FowError::new(
            FowErrorCode::UnknownPower,
            "major power does not exist in world state",
        )
    })?;
    if power_side_id != side {
        return Err(FowError::new(
            FowErrorCode::OwnershipMismatch,
            "major power does not belong to requested viewing side",
        ));
    }
    if power_capitulated {
        return Err(FowError::new(
            FowErrorCode::InactiveSide,
            "capitulated major power cannot project theater slice",
        ));
    }
    let (owner_power, node_kind) = node_fields.ok_or_else(|| {
        FowError::new(
            FowErrorCode::UnknownCommandNode,
            "theater command node does not exist",
        )
    })?;
    if owner_power != major_power_id {
        return Err(FowError::new(
            FowErrorCode::OwnershipMismatch,
            "theater command node is not owned by requested major power",
        ));
    }
    if !matches!(node_kind, CommandNodeKind::TheaterBranchCommand) {
        return Err(FowError::new(
            FowErrorCode::InvalidCommandNodeKind,
            "requested command node is not a TheaterBranchCommand",
        ));
    }
    Ok(())
}

/// Validates steps 3–6 of [`TheaterFowSlice`] authorization precedence (`§2.4 #5`) against
/// diplomacy major-power state and command-node ownership metadata.
pub(crate) fn validate_theater_scope(
    major_powers: &BTreeMap<MajorPowerId, MajorPowerPublicView>,
    command_node_metadata: &BTreeMap<CommandNodeId, (MajorPowerId, CommandNodeKind)>,
    side: &SideId,
    major_power_id: &MajorPowerId,
    theater_node_id: &CommandNodeId,
) -> Result<(), FowError> {
    let power_fields = major_powers
        .get(major_power_id)
        .map(|power| (&power.side_id, power.capitulated));
    let node_fields = command_node_metadata
        .get(theater_node_id)
        .map(|(owner_power, node_kind)| (owner_power, node_kind));
    validate_theater_scope_fields(power_fields, node_fields, side, major_power_id)
}

/// Validates steps 3–6 of [`TheaterFowSlice`] authorization precedence directly on live `WorldState`.
pub(crate) fn validate_theater_scope_live(
    world: &WorldState,
    side: &SideId,
    major_power_id: &MajorPowerId,
    theater_node_id: &CommandNodeId,
) -> Result<(), FowError> {
    let power_fields = world
        .diplomacy_weather()
        .major_powers
        .get(major_power_id)
        .map(|power| (&power.side_id, power.capitulated));
    let node_fields = world
        .entities()
        .command_nodes
        .get(theater_node_id)
        .map(|node| (&node.major_power_id, &node.kind));
    validate_theater_scope_fields(power_fields, node_fields, side, major_power_id)
}

/// Borrowed theater subtree entity collections used to derive dynamic AO anchors.
struct TheaterSubtreeReferences<'a> {
    command_nodes: &'a BTreeMap<CommandNodeId, CommandNodeState>,
    ground_units: &'a BTreeMap<UnitId, DetailedGroundUnitView>,
    port_ships: &'a BTreeMap<ShipId, DetailedPortShipView>,
    task_forces: &'a BTreeMap<TaskForceId, DetailedTaskForceView>,
    air_wings: &'a BTreeMap<AirWingId, DetailedAirWingView>,
}

/// Owned theater command subtree collections partitioned out of a [`FowView`].
struct TheaterSubtreeEntities {
    command_nodes: BTreeMap<CommandNodeId, CommandNodeState>,
    ground_units: BTreeMap<UnitId, DetailedGroundUnitView>,
    port_ships: BTreeMap<ShipId, DetailedPortShipView>,
    task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>,
    air_wings: BTreeMap<AirWingId, DetailedAirWingView>,
}

impl TheaterSubtreeEntities {
    /// Borrows all five subtree entity maps as a [`TheaterSubtreeReferences`] view.
    fn as_references(&self) -> TheaterSubtreeReferences<'_> {
        TheaterSubtreeReferences {
            command_nodes: &self.command_nodes,
            ground_units: &self.ground_units,
            port_ships: &self.port_ships,
            task_forces: &self.task_forces,
            air_wings: &self.air_wings,
        }
    }
}

/// Resolves the maximum effective naval sensor range across all ships in `task_force`.
fn detailed_task_force_sensor_range(
    scenario: &StaticScenario,
    task_force: &DetailedTaskForceView,
) -> u8 {
    task_force
        .ships
        .iter()
        .filter_map(|ship| {
            scenario
                .effective_naval_stats(&ship.unit_type_id, ship.refit_tier)
                .ok()
                .map(|stats| stats.sensor_range)
        })
        .max()
        .unwrap_or(0)
}

/// Collects `(anchor_coord, base_radius)` pairs across all subtree Field HQs, ground units, port
/// ships, task forces, air wings, and queued production items.
fn collect_theater_anchors(
    fow_view: &FowView,
    scenario: &StaticScenario,
    major_power_id: &MajorPowerId,
    subtree_references: &TheaterSubtreeReferences<'_>,
) -> Vec<(HexCoord, u8)> {
    let mut anchors = Vec::new();

    for node in subtree_references.command_nodes.values() {
        if let CommandNodeKind::FieldHq { hex } = node.kind {
            anchors.push((hex, FIELD_HQ_SENSOR_RANGE));
        }
    }
    for unit in subtree_references.ground_units.values() {
        let base_radius = scenario
            .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)
            .map_or(0, |stats| stats.sensor_range);
        match &unit.location {
            GroundUnitLocationView::LandHex { coord } => anchors.push((*coord, base_radius)),
            GroundUnitLocationView::Embarked { task_force_id } => {
                if let Some(carrier) = fow_view.friendly_task_forces.get(task_force_id) {
                    anchors.push((carrier.sea_hex, base_radius));
                }
            }
        }
    }
    for ship in subtree_references.port_ships.values() {
        let base_radius = scenario
            .effective_naval_stats(&ship.unit_type_id, ship.refit_tier)
            .map_or(0, |stats| stats.sensor_range);
        anchors.push((ship.port_hex, base_radius));
    }
    for task_force in subtree_references.task_forces.values() {
        let base_radius = detailed_task_force_sensor_range(scenario, task_force);
        anchors.push((task_force.sea_hex, base_radius));
    }
    for air_wing in subtree_references.air_wings.values() {
        let base_radius = scenario
            .effective_air_stats(&air_wing.unit_type_id, air_wing.refit_tier)
            .map_or(0, |stats| stats.sensor_range);
        anchors.push((air_wing.airfield_hex, base_radius));
    }
    if let Some(queue) = fow_view.economy.production_queue.get(major_power_id) {
        for item in queue {
            if subtree_references
                .command_nodes
                .contains_key(&item.command_node_id)
            {
                anchors.push((item.target_hex, 0));
            }
        }
    }

    anchors
}

/// Extracts all friendly command nodes and subordinate entities belonging to `theater_node_id`.
fn collect_theater_subtree_entities(
    fow_view: &FowView,
    theater_node_id: &CommandNodeId,
) -> TheaterSubtreeEntities {
    let mut command_nodes = BTreeMap::new();
    for (node_id, node) in &fow_view.friendly_command_nodes {
        let is_target_theater = node_id == theater_node_id;
        let is_direct_child_hq = matches!(node.kind, CommandNodeKind::FieldHq { .. })
            && node.parent.as_ref() == Some(theater_node_id);
        if is_target_theater || is_direct_child_hq {
            command_nodes.insert(node_id.clone(), node.clone());
        }
    }
    let ground_units = fow_view
        .friendly_ground_units
        .iter()
        .filter(|(_, unit)| command_nodes.contains_key(&unit.command_node_id))
        .map(|(unit_id, unit)| (unit_id.clone(), unit.clone()))
        .collect();
    let port_ships = fow_view
        .friendly_port_ships
        .iter()
        .filter(|(_, ship)| command_nodes.contains_key(&ship.command_node_id))
        .map(|(ship_id, ship)| (ship_id.clone(), ship.clone()))
        .collect();
    let task_forces = fow_view
        .friendly_task_forces
        .iter()
        .filter(|(_, task_force)| command_nodes.contains_key(&task_force.command_node_id))
        .map(|(task_force_id, task_force)| (task_force_id.clone(), task_force.clone()))
        .collect();
    let air_wings = fow_view
        .friendly_air_wings
        .iter()
        .filter(|(_, air_wing)| command_nodes.contains_key(&air_wing.command_node_id))
        .map(|(air_wing_id, air_wing)| (air_wing_id.clone(), air_wing.clone()))
        .collect();

    TheaterSubtreeEntities {
        command_nodes,
        ground_units,
        port_ships,
        task_forces,
        air_wings,
    }
}

/// Expands an optional bounding [`HexRect`] to include `coord`.
fn expand_hex_rect(bounds: Option<HexRect>, coord: HexCoord) -> HexRect {
    match bounds {
        None => HexRect {
            min_x: coord.x,
            min_y: coord.y,
            max_x: coord.x,
            max_y: coord.y,
        },
        Some(existing) => HexRect {
            min_x: existing.min_x.min(coord.x),
            min_y: existing.min_y.min(coord.y),
            max_x: existing.max_x.max(coord.x),
            max_y: existing.max_y.max(coord.y),
        },
    }
}

/// Expands all theater anchor disks by `ao_margin_hexes` (clamped by [`MAX_THEATER_AO_RADIUS`])
/// into the union AO hex set and optional bounding rectangle.
fn derive_theater_ao_hexes(
    scenario: &StaticScenario,
    anchors: Vec<(HexCoord, u8)>,
    ao_margin_hexes: Option<u8>,
) -> (BTreeSet<HexId>, Option<HexRect>) {
    let margin = ao_margin_hexes.unwrap_or(DEFAULT_THEATER_AO_MARGIN_HEXES);
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let mut ao_hex_set = BTreeSet::new();
    let mut bounds = None;

    for (anchor_coord, base_radius) in anchors {
        let clamped_radius = base_radius
            .saturating_add(margin)
            .min(MAX_THEATER_AO_RADIUS);
        for_each_hex_in_radius(
            map_width,
            map_height,
            anchor_coord,
            clamped_radius,
            |hex_id, coord| {
                ao_hex_set.insert(hex_id);
                bounds = Some(expand_hex_rect(bounds, coord));
            },
        );
    }

    (ao_hex_set, bounds)
}

/// Collects weather zone states intersecting the projected AO `hexes`.
fn filter_ao_weather_zones(
    fow_view: &FowView,
    scenario: &StaticScenario,
    hexes: &[FowHexView],
) -> BTreeMap<WeatherZoneId, WeatherState> {
    let mut weather_zones = BTreeMap::new();
    for entry in hexes {
        if let Ok(static_hex) = scenario.static_hex(entry.hex_id)
            && let Ok(zone_id) = scenario.weather_zone_for_slot(static_hex.weather_zone)
            && let Some(&weather_state) = fow_view.weather_zones.get(zone_id)
        {
            weather_zones.insert(zone_id.clone(), weather_state);
        }
    }
    weather_zones
}

/// Filters `entries` to those whose resolved coordinate falls inside `ao_hex_set`.
fn filter_entries_in_ao<Key, Entry>(
    entries: &BTreeMap<Key, Entry>,
    scenario: &StaticScenario,
    ao_hex_set: &BTreeSet<HexId>,
    entry_coord: impl Fn(&Entry) -> HexCoord,
) -> BTreeMap<Key, Entry>
where
    Key: Ord + Clone,
    Entry: Clone,
{
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    entries
        .iter()
        .filter(|(_, entry)| {
            entry_coord(entry)
                .checked_to_hex_id(map_width, map_height)
                .is_some_and(|hex_id| ao_hex_set.contains(&hex_id))
        })
        .map(|(key, entry)| (key.clone(), entry.clone()))
        .collect()
}

/// Filters all six spotted non-friendly entity categories in `fow_view` to `ao_hex_set`.
fn filter_spotted_entities_in_ao(
    fow_view: &FowView,
    scenario: &StaticScenario,
    ao_hex_set: &BTreeSet<HexId>,
) -> SpottedEntitiesProjection {
    SpottedEntitiesProjection {
        ground_units: filter_entries_in_ao(
            &fow_view.spotted_ground_units,
            scenario,
            ao_hex_set,
            |unit| unit.hex,
        ),
        port_ships: filter_entries_in_ao(
            &fow_view.spotted_port_ships,
            scenario,
            ao_hex_set,
            |ship| ship.port_hex,
        ),
        task_forces: filter_entries_in_ao(
            &fow_view.spotted_task_forces,
            scenario,
            ao_hex_set,
            |task_force| task_force.sea_hex,
        ),
        air_wings: filter_entries_in_ao(
            &fow_view.spotted_air_wings,
            scenario,
            ao_hex_set,
            |air_wing| air_wing.airfield_hex,
        ),
        field_hqs: filter_entries_in_ao(
            &fow_view.spotted_field_hqs,
            scenario,
            ao_hex_set,
            |field_hq| field_hq.hex,
        ),
        fixed_attachments: filter_entries_in_ao(
            &fow_view.spotted_fixed_attachments,
            scenario,
            ao_hex_set,
            |attachment| attachment.hex,
        ),
    }
}

/// Filters non-subtree land-deployed friendly ground units located inside `ao_hex_set`.
fn filter_allied_in_ao_ground_units(
    fow_view: &FowView,
    scenario: &StaticScenario,
    subtree_ground_units: &BTreeMap<UnitId, DetailedGroundUnitView>,
    ao_hex_set: &BTreeSet<HexId>,
) -> BTreeMap<UnitId, DetailedGroundUnitView> {
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    fow_view
        .friendly_ground_units
        .iter()
        .filter(|(unit_id, unit)| {
            !subtree_ground_units.contains_key(*unit_id)
                && matches!(
                    unit.location,
                    GroundUnitLocationView::LandHex { coord }
                        if coord
                            .checked_to_hex_id(map_width, map_height)
                            .is_some_and(|hex_id| ao_hex_set.contains(&hex_id))
                )
        })
        .map(|(unit_id, unit)| (unit_id.clone(), unit.clone()))
        .collect()
}

/// Projects a dynamically AO-bounded [`TheaterFowSlice`] purely from a validated [`FowView`] and
/// immutable [`StaticScenario`] (used uniformly for live and Stage 2 frozen slices).
pub(crate) fn build_theater_fow_slice_from_fow_view(
    fow_view: &FowView,
    scenario: &StaticScenario,
    major_power_id: &MajorPowerId,
    theater_node_id: &CommandNodeId,
    ao_margin_hexes: Option<u8>,
) -> TheaterFowSlice {
    let subtree_entities = collect_theater_subtree_entities(fow_view, theater_node_id);
    let subtree_references = subtree_entities.as_references();
    let anchors = collect_theater_anchors(fow_view, scenario, major_power_id, &subtree_references);
    let (ao_hex_set, ao_bounds) = derive_theater_ao_hexes(scenario, anchors, ao_margin_hexes);

    let hexes: Vec<FowHexView> = fow_view
        .hexes
        .iter()
        .filter(|entry| ao_hex_set.contains(&entry.hex_id))
        .cloned()
        .collect();
    let weather_zones = filter_ao_weather_zones(fow_view, scenario, &hexes);
    let allied_in_ao_ground_units = filter_allied_in_ao_ground_units(
        fow_view,
        scenario,
        &subtree_entities.ground_units,
        &ao_hex_set,
    );
    let friendly_fixed_attachments = filter_entries_in_ao(
        &fow_view.friendly_fixed_attachments,
        scenario,
        &ao_hex_set,
        |attachment| attachment.hex,
    );
    let spotted = filter_spotted_entities_in_ao(fow_view, scenario, &ao_hex_set);

    TheaterFowSlice {
        viewing_side: fow_view.viewing_side.clone(),
        major_power_id: major_power_id.clone(),
        theater_node_id: theater_node_id.clone(),
        turn: fow_view.turn,
        active_side: fow_view.active_side,
        active_power: fow_view.active_power.clone(),
        victor: fow_view.victor,
        state_revision: fow_view.state_revision,
        ao_bounds,
        weather_zones,
        diplomacy: fow_view.diplomacy.clone(),
        subtree_command_nodes: subtree_entities.command_nodes,
        subtree_ground_units: subtree_entities.ground_units,
        subtree_port_ships: subtree_entities.port_ships,
        subtree_task_forces: subtree_entities.task_forces,
        subtree_air_wings: subtree_entities.air_wings,
        allied_in_ao_ground_units,
        friendly_fixed_attachments,
        hexes,
        spotted_ground_units: spotted.ground_units,
        spotted_port_ships: spotted.port_ships,
        spotted_task_forces: spotted.task_forces,
        spotted_air_wings: spotted.air_wings,
        spotted_field_hqs: spotted.field_hqs,
        spotted_fixed_attachments: spotted.fixed_attachments,
    }
}

/// Enumerates `(ChunkId, chunk_x, chunk_y)` intersecting `viewport` in row-major order, returning
/// an empty vector for inverted or completely off-map rectangles (matching `query_viewport_chunks`).
fn viewport_chunk_coordinates(
    scenario: &StaticScenario,
    viewport: HexRect,
) -> Vec<(ChunkId, u16, u16)> {
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    if viewport.min_x > viewport.max_x
        || viewport.min_y > viewport.max_y
        || viewport.min_x >= map_width
        || viewport.min_y >= map_height
        || map_width == 0
        || map_height == 0
    {
        return Vec::new();
    }

    let clamped_max_x = viewport.max_x.min(map_width - 1);
    let clamped_max_y = viewport.max_y.min(map_height - 1);
    let min_chunk_x = viewport.min_x / CHUNK_SIZE;
    let max_chunk_x = clamped_max_x / CHUNK_SIZE;
    let min_chunk_y = viewport.min_y / CHUNK_SIZE;
    let max_chunk_y = clamped_max_y / CHUNK_SIZE;
    let chunk_columns = scenario.chunk_cols();

    let mut chunks = Vec::new();
    for chunk_y in min_chunk_y..=max_chunk_y {
        for chunk_x in min_chunk_x..=max_chunk_x {
            let chunk_id =
                ChunkId(u32::from(chunk_y) * u32::from(chunk_columns) + u32::from(chunk_x));
            chunks.push((chunk_id, chunk_x, chunk_y));
        }
    }
    chunks
}

/// Resolves the owning nation and on-map hex of a command-link subordinate, returning `None` when
/// absent or embarked.
fn resolve_command_subordinate<'a>(
    world: &'a WorldState,
    subordinate: &CommandableEntityRef,
) -> Option<(&'a NationId, HexId)> {
    let entities = world.entities();
    match subordinate {
        CommandableEntityRef::GroundUnit { id } => {
            let unit = entities.ground_units.get(id)?;
            let GroundUnitLocation::LandHex { hex } = unit.location else {
                return None;
            };
            Some((&unit.owner_nation, hex))
        }
        CommandableEntityRef::PortShip { id } => {
            let ship = entities.port_ships.get(id)?;
            Some((&ship.owner_nation, ship.port_hex))
        }
        CommandableEntityRef::TaskForce { id } => {
            let task_force = entities.task_forces.get(id)?;
            Some((&task_force.owner_nation, task_force.sea_hex))
        }
        CommandableEntityRef::AirWing { id } => {
            let air_wing = entities.air_wings.get(id)?;
            Some((&air_wing.owner_nation, air_wing.airfield_hex))
        }
    }
}

/// Resolves an allowlisted [`RenderCommandLinkView`] for `link` in faction (`Some(side)`) or
/// observer (`None`) mode, excluding embarked subordinates and inactive/foreign links.
pub(crate) fn project_command_link(
    world: &WorldState,
    link: &CommandLinkRef,
    viewing_side: Option<&SideId>,
) -> Result<Option<RenderCommandLinkView>, FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();

    let Some(hq_node) = entities.command_nodes.get(&link.hq_id) else {
        return Ok(None);
    };
    let CommandNodeKind::FieldHq { hex: hq_hex } = hq_node.kind else {
        return Ok(None);
    };
    if let Some(side) = viewing_side
        && !is_power_active_on_side(world, &hq_node.major_power_id, side)
    {
        return Ok(None);
    }

    let Some((owner_nation, subordinate_hex_id)) =
        resolve_command_subordinate(world, &link.subordinate)
    else {
        return Ok(None);
    };
    if let Some(side) = viewing_side
        && !is_nation_active_on_side(world, owner_nation, side)
    {
        return Ok(None);
    }

    Ok(Some(RenderCommandLinkView {
        hq_id: link.hq_id.clone(),
        hq_hex,
        subordinate: link.subordinate.clone(),
        subordinate_hex: resolve_hex_coord(scenario, subordinate_hex_id)?,
    }))
}

/// Builds a single [`RenderHexTile`] combining static terrain/infrastructure with a [`FowHexView`].
fn build_render_hex_tile(
    scenario: &StaticScenario,
    hex_id: HexId,
    coord: HexCoord,
    dynamic_view: FowHexView,
) -> Result<RenderHexTile, FowError> {
    let static_hex = scenario.static_hex(hex_id).map_err(|_| {
        FowError::new(
            FowErrorCode::SimCoreError,
            "static hex missing for in-bounds render tile",
        )
    })?;
    let weather_zone_id = scenario
        .weather_zone_for_slot(static_hex.weather_zone)
        .map_err(|_| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "weather zone slot missing from static scenario",
            )
        })?
        .clone();
    let sea_zone_id = match static_hex.sea_zone {
        Some(slot) => Some(
            scenario
                .sea_zone_for_slot(slot)
                .map_err(|_| {
                    FowError::new(
                        FowErrorCode::SimCoreError,
                        "sea zone slot missing from static scenario",
                    )
                })?
                .clone(),
        ),
        None => None,
    };

    Ok(RenderHexTile {
        hex_id,
        coord,
        terrain: static_hex.terrain,
        weather_zone_id,
        sea_zone_id,
        city_name: scenario.city_name(hex_id).map(str::to_owned),
        victory_points: static_hex.victory_points,
        port_level: static_hex.port_level,
        airfield_level: static_hex.airfield_level,
        depot_level: static_hex.depot_level,
        rail: static_hex.rail,
        road: static_hex.road,
        river_mask: static_hex.river_mask,
        strait_mask: static_hex.strait_mask,
        has_deposit: scenario.deposit_hexes().contains_key(&hex_id),
        visibility: dynamic_view.visibility,
        owner: dynamic_view.owner,
        supply_level: dynamic_view.supply_level,
        infra_damage: dynamic_view.infra_damage,
        air_interdiction: dynamic_view.air_interdiction,
        fort_level: dynamic_view.fort_level,
        civilian_factories: dynamic_view.civilian_factories,
        military_factories: dynamic_view.military_factories,
        mine_developed: dynamic_view.mine_developed,
    })
}

/// Projects detailed and spotted land-deployed ground units in one chunk into `bucket`.
fn project_chunk_ground_units(
    world: &WorldState,
    unit_ids: &BTreeSet<UnitId>,
    side_visibility: Option<&SideVisibility>,
    bucket: &mut FrozenChunkBucket,
) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();
    for unit_id in unit_ids {
        let Some(unit) = entities.ground_units.get(unit_id) else {
            continue;
        };
        let GroundUnitLocation::LandHex { hex } = unit.location else {
            continue;
        };
        match classify_entity_visibility(
            world,
            EntityOwner::Nation(&unit.owner_nation),
            Some(hex),
            side_visibility,
        ) {
            EntityVisibilityClass::Detailed => {
                bucket
                    .detailed_ground_units
                    .push(to_detailed_ground_unit(scenario, unit_id, unit)?);
            }
            EntityVisibilityClass::Spotted => {
                if let Some(spotted) = to_spotted_ground_unit(scenario, unit_id, unit)? {
                    bucket.spotted_ground_units.push(spotted);
                }
            }
            EntityVisibilityClass::Hidden => {}
        }
    }
    Ok(())
}

/// Projects detailed and spotted port ships in one chunk into `bucket`.
fn project_chunk_port_ships(
    world: &WorldState,
    ship_ids: &BTreeSet<ShipId>,
    side_visibility: Option<&SideVisibility>,
    bucket: &mut FrozenChunkBucket,
) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();
    for ship_id in ship_ids {
        let Some(ship) = entities.port_ships.get(ship_id) else {
            continue;
        };
        match classify_entity_visibility(
            world,
            EntityOwner::Nation(&ship.owner_nation),
            Some(ship.port_hex),
            side_visibility,
        ) {
            EntityVisibilityClass::Detailed => {
                bucket
                    .detailed_port_ships
                    .push(to_detailed_port_ship(scenario, ship_id, ship)?);
            }
            EntityVisibilityClass::Spotted => {
                bucket
                    .spotted_port_ships
                    .push(to_spotted_port_ship(scenario, ship_id, ship)?);
            }
            EntityVisibilityClass::Hidden => {}
        }
    }
    Ok(())
}

/// Projects detailed and spotted sea task forces in one chunk into `bucket`.
fn project_chunk_task_forces(
    world: &WorldState,
    task_force_ids: &BTreeSet<TaskForceId>,
    side_visibility: Option<&SideVisibility>,
    bucket: &mut FrozenChunkBucket,
) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();
    for task_force_id in task_force_ids {
        let Some(task_force) = entities.task_forces.get(task_force_id) else {
            continue;
        };
        match classify_entity_visibility(
            world,
            EntityOwner::Nation(&task_force.owner_nation),
            Some(task_force.sea_hex),
            side_visibility,
        ) {
            EntityVisibilityClass::Detailed => {
                bucket.detailed_task_forces.push(to_detailed_task_force(
                    scenario,
                    task_force_id,
                    task_force,
                )?);
            }
            EntityVisibilityClass::Spotted => {
                bucket.spotted_task_forces.push(to_spotted_task_force(
                    scenario,
                    task_force_id,
                    task_force,
                )?);
            }
            EntityVisibilityClass::Hidden => {}
        }
    }
    Ok(())
}

/// Projects detailed and spotted air wings in one chunk into `bucket`.
fn project_chunk_air_wings(
    world: &WorldState,
    air_wing_ids: &BTreeSet<AirWingId>,
    side_visibility: Option<&SideVisibility>,
    bucket: &mut FrozenChunkBucket,
) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();
    for air_wing_id in air_wing_ids {
        let Some(air_wing) = entities.air_wings.get(air_wing_id) else {
            continue;
        };
        match classify_entity_visibility(
            world,
            EntityOwner::Nation(&air_wing.owner_nation),
            Some(air_wing.airfield_hex),
            side_visibility,
        ) {
            EntityVisibilityClass::Detailed => {
                bucket.detailed_air_wings.push(to_detailed_air_wing(
                    scenario,
                    air_wing_id,
                    air_wing,
                )?);
            }
            EntityVisibilityClass::Spotted => {
                bucket.spotted_air_wings.push(to_spotted_air_wing(
                    scenario,
                    air_wing_id,
                    air_wing,
                )?);
            }
            EntityVisibilityClass::Hidden => {}
        }
    }
    Ok(())
}

/// Projects detailed and spotted on-map Field HQs in one chunk into `bucket`.
fn project_chunk_field_hqs(
    world: &WorldState,
    node_ids: &BTreeSet<CommandNodeId>,
    side_visibility: Option<&SideVisibility>,
    bucket: &mut FrozenChunkBucket,
) {
    let scenario = world.static_scenario();
    let entities = world.entities();
    for node_id in node_ids {
        let Some(node) = entities.command_nodes.get(node_id) else {
            continue;
        };
        let CommandNodeKind::FieldHq { hex } = node.kind else {
            continue;
        };
        match classify_entity_visibility(
            world,
            EntityOwner::MajorPower(&node.major_power_id),
            scenario.hex_id(hex).ok(),
            side_visibility,
        ) {
            EntityVisibilityClass::Detailed => {
                if let Some(view) = to_field_hq_view(node_id, node) {
                    bucket.detailed_field_hqs.push(view);
                }
            }
            EntityVisibilityClass::Spotted => {
                if let Some(spotted) = to_spotted_field_hq(node_id, node) {
                    bucket.spotted_field_hqs.push(spotted);
                }
            }
            EntityVisibilityClass::Hidden => {}
        }
    }
}

/// Projects detailed and spotted fixed attachments in one chunk into `bucket`.
fn project_chunk_fixed_attachments(
    world: &WorldState,
    attachment_ids: &BTreeSet<AttachmentId>,
    side_visibility: Option<&SideVisibility>,
    bucket: &mut FrozenChunkBucket,
) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();
    for attachment_id in attachment_ids {
        let Some(attachment) = entities.fixed_attachments.get(attachment_id) else {
            continue;
        };
        match classify_entity_visibility(
            world,
            EntityOwner::MajorPower(&attachment.owner_power),
            Some(attachment.hex),
            side_visibility,
        ) {
            EntityVisibilityClass::Detailed => {
                bucket
                    .detailed_fixed_attachments
                    .push(to_fixed_attachment_view(scenario, attachment)?);
            }
            EntityVisibilityClass::Spotted => {
                bucket
                    .spotted_fixed_attachments
                    .push(to_fixed_attachment_view(scenario, attachment)?);
            }
            EntityVisibilityClass::Hidden => {}
        }
    }
    Ok(())
}

/// Projects allowlisted command links in one chunk into `bucket`.
fn project_chunk_command_links(
    world: &WorldState,
    links: &BTreeSet<CommandLinkRef>,
    viewing_side: Option<&SideId>,
    bucket: &mut FrozenChunkBucket,
) -> Result<(), FowError> {
    for link in links {
        if let Some(projected_link) = project_command_link(world, link, viewing_side)? {
            bucket.command_links.push(projected_link);
        }
    }
    Ok(())
}

/// Projects entity vectors and command links strictly within one `16x16` chunk from `WorldState`.
fn project_live_chunk_bucket(
    world: &WorldState,
    chunk_id: ChunkId,
    chunk_revision: u32,
    side_visibility: Option<&SideVisibility>,
) -> Result<FrozenChunkBucket, FowError> {
    let mut bucket = FrozenChunkBucket::empty(chunk_revision);
    let Some(dynamic_chunk) = world.dynamic_chunk(chunk_id) else {
        return Ok(bucket);
    };
    let viewing_side = side_visibility.map(SideVisibility::side_id);

    project_chunk_ground_units(
        world,
        dynamic_chunk.ground_units,
        side_visibility,
        &mut bucket,
    )?;
    project_chunk_port_ships(
        world,
        dynamic_chunk.port_ships,
        side_visibility,
        &mut bucket,
    )?;
    project_chunk_task_forces(
        world,
        dynamic_chunk.task_forces,
        side_visibility,
        &mut bucket,
    )?;
    project_chunk_air_wings(world, dynamic_chunk.air_wings, side_visibility, &mut bucket)?;
    project_chunk_field_hqs(world, dynamic_chunk.field_hqs, side_visibility, &mut bucket);
    project_chunk_fixed_attachments(
        world,
        dynamic_chunk.fixed_attachments,
        side_visibility,
        &mut bucket,
    )?;
    project_chunk_command_links(
        world,
        dynamic_chunk.command_links,
        viewing_side,
        &mut bucket,
    )?;

    Ok(bucket)
}

/// Captures frozen per-chunk entity buckets and command links across the map for `Stage2Strategic`.
pub(crate) fn capture_frozen_chunk_buckets(
    world: &WorldState,
    side_visibility: &SideVisibility,
    chunk_revisions: &[u32],
) -> Result<Vec<FrozenChunkBucket>, FowError> {
    let scenario = world.static_scenario();
    let chunk_count = usize::from(scenario.chunk_cols()) * usize::from(scenario.chunk_rows());
    let mut buckets = Vec::with_capacity(chunk_count);
    for chunk_index in 0..chunk_count {
        let raw_chunk_id = u32::try_from(chunk_index).map_err(|_| {
            FowError::new(
                FowErrorCode::IntegerOverflow,
                "chunk index exceeded u32 bounds",
            )
        })?;
        let chunk_revision = chunk_revisions.get(chunk_index).copied().unwrap_or(1);
        buckets.push(project_live_chunk_bucket(
            world,
            ChunkId(raw_chunk_id),
            chunk_revision,
            Some(side_visibility),
        )?);
    }
    Ok(buckets)
}

/// Header fields stamped onto an assembled [`RenderSlice`].
struct RenderSliceHeader {
    viewing_side: Option<SideId>,
    is_observer: bool,
    turn: u32,
    active_side: PlayableSide,
    active_power: MajorPowerId,
    victor: Option<PlayableSide>,
    state_revision: u32,
}

/// Source abstraction parameterizing viewport-bounded [`RenderSlice`] assembly across live
/// [`WorldState`] and Stage 2 frozen snapshots with zero full-map scans (`CINV-8`).
trait RenderSliceChunkSource {
    /// Returns the immutable scenario backing this render slice.
    fn scenario(&self) -> &StaticScenario;
    /// Builds the top-level [`RenderSliceHeader`] metadata.
    fn header(&self) -> RenderSliceHeader;
    /// Resolves the entity and command-link bucket for one intersecting chunk.
    fn chunk_bucket(&self, chunk_id: ChunkId) -> Result<FrozenChunkBucket, FowError>;
    /// Resolves the live or frozen [`WeatherState`] for an intersecting weather zone.
    fn weather_state(&self, zone_id: &WeatherZoneId) -> Option<WeatherState>;
    /// Returns `true` iff a convoy route sent by `sender` is allowlisted for this slice.
    fn is_convoy_route_visible(&self, sender: &MajorPowerId) -> bool;
    /// Resolves the current interdiction basis points for an allowlisted convoy route.
    fn convoy_interdiction_bps(&self, route_id: &ConvoyRouteId) -> u16;
    /// Resolves the dynamic [`FowHexView`] for one in-bounds hex inside an intersecting chunk.
    fn hex_view(&self, hex_id: HexId, coord: HexCoord) -> Result<FowHexView, FowError>;
}

/// Live [`WorldState`] chunk source backing synced faction and observer [`RenderSlice`] queries.
struct LiveRenderSliceSource<'a> {
    world: &'a WorldState,
    side_visibility: Option<&'a SideVisibility>,
    state_revision: u32,
    chunk_revisions: &'a [u32],
}

impl RenderSliceChunkSource for LiveRenderSliceSource<'_> {
    fn scenario(&self) -> &StaticScenario {
        self.world.static_scenario()
    }

    fn header(&self) -> RenderSliceHeader {
        let turn_metadata = self.world.turn_meta();
        let viewing_side = self.side_visibility.map(SideVisibility::side_id);
        RenderSliceHeader {
            viewing_side: viewing_side.cloned(),
            is_observer: viewing_side.is_none(),
            turn: turn_metadata.turn,
            active_side: turn_metadata.active_side,
            active_power: turn_metadata.active_power.clone(),
            victor: turn_metadata.victor,
            state_revision: self.state_revision,
        }
    }

    fn chunk_bucket(&self, chunk_id: ChunkId) -> Result<FrozenChunkBucket, FowError> {
        let chunk_index = usize::try_from(chunk_id.0).unwrap_or(0);
        let chunk_revision = self.chunk_revisions.get(chunk_index).copied().unwrap_or(1);
        project_live_chunk_bucket(self.world, chunk_id, chunk_revision, self.side_visibility)
    }

    fn weather_state(&self, zone_id: &WeatherZoneId) -> Option<WeatherState> {
        self.world
            .diplomacy_weather()
            .weather_zones
            .get(zone_id)
            .copied()
    }

    fn is_convoy_route_visible(&self, sender: &MajorPowerId) -> bool {
        let viewing_side = self.side_visibility.map(SideVisibility::side_id);
        viewing_side.is_none_or(|side| is_power_on_side(self.world, sender, side))
    }

    fn convoy_interdiction_bps(&self, route_id: &ConvoyRouteId) -> u16 {
        self.world
            .economy()
            .convoy_interdiction_bps
            .get(route_id)
            .copied()
            .unwrap_or(0)
    }

    fn hex_view(&self, hex_id: HexId, _coord: HexCoord) -> Result<FowHexView, FowError> {
        let hex_visibility = self
            .side_visibility
            .map_or(HexVisibility::Persistent, |visibility_mask| {
                visibility_mask.visibility_of(hex_id)
            });
        let viewing_side = self.side_visibility.map(SideVisibility::side_id);
        project_fow_hex(self.world, hex_id, hex_visibility, viewing_side)
    }
}

/// Frozen Stage 2 chunk source serving `O(viewport_chunks)` slices with zero live world reads.
struct FrozenRenderSliceSource<'a> {
    scenario: &'a StaticScenario,
    frozen_fow: &'a FowView,
    frozen_buckets: &'a [FrozenChunkBucket],
}

impl RenderSliceChunkSource for FrozenRenderSliceSource<'_> {
    fn scenario(&self) -> &StaticScenario {
        self.scenario
    }

    fn header(&self) -> RenderSliceHeader {
        RenderSliceHeader {
            viewing_side: Some(self.frozen_fow.viewing_side.clone()),
            is_observer: false,
            turn: self.frozen_fow.turn,
            active_side: self.frozen_fow.active_side,
            active_power: self.frozen_fow.active_power.clone(),
            victor: self.frozen_fow.victor,
            state_revision: self.frozen_fow.state_revision,
        }
    }

    fn chunk_bucket(&self, chunk_id: ChunkId) -> Result<FrozenChunkBucket, FowError> {
        let chunk_index = usize::try_from(chunk_id.0).unwrap_or(0);
        self.frozen_buckets
            .get(chunk_index)
            .cloned()
            .ok_or_else(|| {
                FowError::new(
                    FowErrorCode::SimCoreError,
                    "frozen Stage 2 chunk bucket missing for in-bounds chunk",
                )
            })
    }

    fn weather_state(&self, zone_id: &WeatherZoneId) -> Option<WeatherState> {
        self.frozen_fow.weather_zones.get(zone_id).copied()
    }

    fn is_convoy_route_visible(&self, sender: &MajorPowerId) -> bool {
        self.frozen_fow
            .diplomacy
            .major_powers
            .get(sender)
            .is_some_and(|power| power.side_id == self.frozen_fow.viewing_side)
    }

    fn convoy_interdiction_bps(&self, route_id: &ConvoyRouteId) -> u16 {
        self.frozen_fow
            .economy
            .convoy_interdiction_bps
            .get(route_id)
            .copied()
            .unwrap_or(0)
    }

    fn hex_view(&self, hex_id: HexId, coord: HexCoord) -> Result<FowHexView, FowError> {
        Ok(self
            .frozen_fow
            .hex_view(hex_id)
            .cloned()
            .unwrap_or(FowHexView {
                hex_id,
                coord,
                visibility: HexVisibility::Unseen,
                owner: None,
                supply_level: None,
                infra_damage: None,
                air_interdiction: None,
                fort_level: None,
                civilian_factories: None,
                military_factories: None,
                mine_developed: None,
            }))
    }
}

/// Collects intersecting weather zone states and allowlisted convoy routes for one chunk.
fn collect_chunk_static_overlays<Source: RenderSliceChunkSource>(
    source: &Source,
    chunk_id: ChunkId,
    weather_zones: &mut BTreeMap<WeatherZoneId, WeatherState>,
    convoy_routes: &mut BTreeMap<ConvoyRouteId, RenderConvoyRouteView>,
) {
    let scenario = source.scenario();
    let Some(static_chunk) = scenario.static_chunk_ref(chunk_id) else {
        return;
    };
    for zone_id in static_chunk.weather_zones {
        if let Some(weather_state) = source.weather_state(zone_id) {
            weather_zones.insert(zone_id.clone(), weather_state);
        }
    }
    for route_id in static_chunk.convoy_routes {
        if let Some(route_definition) = scenario.convoy_routes().get(route_id)
            && source.is_convoy_route_visible(&route_definition.sender)
        {
            convoy_routes.insert(
                route_id.clone(),
                RenderConvoyRouteView {
                    sender: route_definition.sender.clone(),
                    receiver: route_definition.receiver.clone(),
                    origin_port: route_definition.origin_port,
                    dest_port: route_definition.dest_port,
                    sea_zone_path: route_definition.sea_zone_path.clone(),
                    current_interdiction_bps: source.convoy_interdiction_bps(route_id),
                },
            );
        }
    }
}

/// Rasterizes all in-bounds `16x16` [`RenderHexTile`] entries for chunk `(chunk_x, chunk_y)`.
fn rasterize_chunk_hex_tiles<Source: RenderSliceChunkSource>(
    source: &Source,
    chunk_x: u16,
    chunk_y: u16,
) -> Result<Vec<RenderHexTile>, FowError> {
    let scenario = source.scenario();
    let bounds = chunk_hex_bounds(scenario, chunk_x, chunk_y);
    let mut hexes = Vec::new();
    for row in bounds.rows {
        for column in bounds.columns.clone() {
            let coord = HexCoord::new(column, row);
            if let Some(hex_id) =
                coord.checked_to_hex_id(scenario.map_width(), scenario.map_height())
            {
                let dynamic_view = source.hex_view(hex_id, coord)?;
                hexes.push(build_render_hex_tile(
                    scenario,
                    hex_id,
                    coord,
                    dynamic_view,
                )?);
            }
        }
    }
    Ok(hexes)
}

/// Combines rasterized tiles and a chunk entity bucket into a wire [`RenderSliceChunk`].
fn build_render_slice_chunk(
    chunk_id: ChunkId,
    chunk_x: u16,
    chunk_y: u16,
    hexes: Vec<RenderHexTile>,
    bucket: FrozenChunkBucket,
) -> RenderSliceChunk {
    RenderSliceChunk {
        chunk_id: chunk_id.0,
        chunk_x,
        chunk_y,
        chunk_revision: bucket.chunk_revision,
        hexes,
        detailed_ground_units: bucket.detailed_ground_units,
        detailed_port_ships: bucket.detailed_port_ships,
        detailed_task_forces: bucket.detailed_task_forces,
        detailed_air_wings: bucket.detailed_air_wings,
        detailed_field_hqs: bucket.detailed_field_hqs,
        detailed_fixed_attachments: bucket.detailed_fixed_attachments,
        spotted_ground_units: bucket.spotted_ground_units,
        spotted_port_ships: bucket.spotted_port_ships,
        spotted_task_forces: bucket.spotted_task_forces,
        spotted_air_wings: bucket.spotted_air_wings,
        spotted_field_hqs: bucket.spotted_field_hqs,
        spotted_fixed_attachments: bucket.spotted_fixed_attachments,
    }
}

/// Assembles a viewport-bounded [`RenderSlice`] in `O(viewport_chunks)` time from `source`.
fn assemble_render_slice<Source: RenderSliceChunkSource>(
    source: &Source,
    viewport: HexRect,
) -> Result<RenderSlice, FowError> {
    let intersecting_chunks = viewport_chunk_coordinates(source.scenario(), viewport);
    let mut chunks = Vec::with_capacity(intersecting_chunks.len());
    let mut weather_zones: BTreeMap<WeatherZoneId, WeatherState> = BTreeMap::new();
    let mut convoy_routes: BTreeMap<ConvoyRouteId, RenderConvoyRouteView> = BTreeMap::new();
    let mut command_links_by_key: BTreeMap<
        (CommandNodeId, CommandableEntityRef),
        RenderCommandLinkView,
    > = BTreeMap::new();

    for (chunk_id, chunk_x, chunk_y) in intersecting_chunks {
        let mut bucket = source.chunk_bucket(chunk_id)?;
        for link in bucket.command_links.drain(..) {
            command_links_by_key.insert((link.hq_id.clone(), link.subordinate.clone()), link);
        }
        collect_chunk_static_overlays(source, chunk_id, &mut weather_zones, &mut convoy_routes);
        let hexes = rasterize_chunk_hex_tiles(source, chunk_x, chunk_y)?;
        chunks.push(build_render_slice_chunk(
            chunk_id, chunk_x, chunk_y, hexes, bucket,
        ));
    }

    let header = source.header();
    let command_links: Vec<RenderCommandLinkView> = command_links_by_key.into_values().collect();
    Ok(RenderSlice::new(
        header.viewing_side,
        header.is_observer,
        header.turn,
        header.active_side,
        header.active_power,
        header.victor,
        header.state_revision,
        viewport,
        chunks,
        weather_zones,
        convoy_routes,
        command_links,
    ))
}

/// Builds a viewport-bounded [`RenderSlice`] in live faction (`Some(side_visibility)`) or observer
/// (`None`) mode in `O(viewport_chunks)` time once synced (`CINV-8`).
pub(crate) fn build_live_render_slice(
    world: &WorldState,
    side_visibility: Option<&SideVisibility>,
    state_revision: u32,
    chunk_revisions: &[u32],
    viewport: HexRect,
) -> Result<RenderSlice, FowError> {
    let source = LiveRenderSliceSource {
        world,
        side_visibility,
        state_revision,
        chunk_revisions,
    };
    assemble_render_slice(&source, viewport)
}

/// Builds a Stage 2 map-frozen [`RenderSlice`] strictly from `frozen_fow`, `StaticScenario`, and
/// `frozen_buckets` with zero live `WorldState` reads in `O(viewport_chunks)` time (`CINV-8`).
pub(crate) fn build_frozen_stage2_render_slice(
    scenario: &StaticScenario,
    frozen_fow: &FowView,
    frozen_buckets: &[FrozenChunkBucket],
    viewport: HexRect,
) -> Result<RenderSlice, FowError> {
    let source = FrozenRenderSliceSource {
        scenario,
        frozen_fow,
        frozen_buckets,
    };
    assemble_render_slice(&source, viewport)
}
