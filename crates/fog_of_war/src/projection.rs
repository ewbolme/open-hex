//! Allowlist view projection builders for [`FowView`], [`TheaterFowSlice`], [`RenderSlice`],
//! [`ObserverView`], Stage 2 frozen chunk buckets, and live spotted-entity snapshots (`CINV-2`,
//! `CINV-8`, `RSK-069`, `RSK-081`).

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    AirWingId, AirWingState, AttachmentId, CHUNK_SIZE, ChunkId, CombatSupportInput, CommandLinkRef,
    CommandNodeId, CommandNodeKind, CommandNodeState, CommandableEntityRef, ConvoyRouteId,
    FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexCoord, HexId, HexRect,
    MajorPowerId, NationId, PortShipState, PowerEconomyState, ProductionQueueItem, SafeI64, ShipId,
    SideId, StaticScenario, TaskForceId, TaskForceState, UnitId, WeatherState, WeatherZoneId,
    WorldState,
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
    /// Captures all currently spotted non-friendly entities for `visibility.side_id()`.
    pub(crate) fn capture(world: &WorldState, visibility: &SideVisibility) -> Self {
        let viewing_side = visibility.side_id();
        let scenario = world.static_scenario();
        let entities = world.entities();
        let mut snapshot = Self::default();

        for (unit_id, unit) in &entities.ground_units {
            if let GroundUnitLocation::LandHex { hex } = unit.location
                && is_non_friendly_active_nation(world, &unit.owner_nation, viewing_side)
                && visibility.is_visible(hex)
            {
                snapshot.ground_units.insert(unit_id.clone(), hex);
            }
        }
        for (ship_id, ship) in &entities.port_ships {
            if is_non_friendly_active_nation(world, &ship.owner_nation, viewing_side)
                && visibility.is_visible(ship.port_hex)
            {
                snapshot.port_ships.insert(ship_id.clone(), ship.port_hex);
            }
        }
        for (task_force_id, task_force) in &entities.task_forces {
            if is_non_friendly_active_nation(world, &task_force.owner_nation, viewing_side)
                && visibility.is_visible(task_force.sea_hex)
            {
                let ship_ids = task_force.ships.keys().cloned().collect();
                snapshot
                    .task_forces
                    .insert(task_force_id.clone(), (task_force.sea_hex, ship_ids));
            }
        }
        for (air_wing_id, air_wing) in &entities.air_wings {
            if is_non_friendly_active_nation(world, &air_wing.owner_nation, viewing_side)
                && visibility.is_visible(air_wing.airfield_hex)
            {
                snapshot
                    .air_wings
                    .insert(air_wing_id.clone(), air_wing.airfield_hex);
            }
        }
        for (node_id, node) in &entities.command_nodes {
            if let CommandNodeKind::FieldHq { hex } = node.kind
                && is_non_friendly_active_power(world, &node.major_power_id, viewing_side)
                && let Ok(hex_id) = scenario.hex_id(hex)
                && visibility.is_visible(hex_id)
            {
                snapshot.field_hqs.insert(node_id.clone(), hex);
            }
        }
        for (attachment_id, attachment) in &entities.fixed_attachments {
            if is_non_friendly_active_power(world, &attachment.owner_power, viewing_side)
                && visibility.is_visible(attachment.hex)
            {
                snapshot
                    .fixed_attachments
                    .insert(attachment_id.clone(), attachment.hex);
            }
        }

        snapshot
    }

    /// Returns `true` iff `self` contains any newly spotted or newly relocated non-friendly entity
    /// not identically present in `previous`.
    pub(crate) fn has_new_spotted_over(&self, previous: &Self) -> bool {
        self.ground_units
            .iter()
            .any(|(id, hex)| previous.ground_units.get(id) != Some(hex))
            || self
                .port_ships
                .iter()
                .any(|(id, hex)| previous.port_ships.get(id) != Some(hex))
            || self.task_forces.iter().any(|(id, task_force_summary)| {
                previous.task_forces.get(id) != Some(task_force_summary)
            })
            || self
                .air_wings
                .iter()
                .any(|(id, hex)| previous.air_wings.get(id) != Some(hex))
            || self
                .field_hqs
                .iter()
                .any(|(id, coord)| previous.field_hqs.get(id) != Some(coord))
            || self
                .fixed_attachments
                .iter()
                .any(|(id, hex)| previous.fixed_attachments.get(id) != Some(hex))
    }
}

/// Converts a `sim_core` hex identifier to a [`HexCoord`], mapping errors to [`FowErrorCode::SimCoreError`].
fn resolve_coord(scenario: &StaticScenario, hex_id: HexId) -> Result<HexCoord, FowError> {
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

/// Projects a [`GroundUnitState`] into a detailed allowlist view.
pub(crate) fn to_detailed_ground_unit(
    scenario: &StaticScenario,
    unit_id: &UnitId,
    unit: &GroundUnitState,
) -> Result<DetailedGroundUnitView, FowError> {
    let location = match &unit.location {
        GroundUnitLocation::LandHex { hex } => GroundUnitLocationView::LandHex {
            coord: resolve_coord(scenario, *hex)?,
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
        port_hex: resolve_coord(scenario, ship.port_hex)?,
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
        sea_hex: resolve_coord(scenario, task_force.sea_hex)?,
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
        Some(active) => Some(ActiveAirDirectiveView {
            directive: active.directive,
            target_hex: resolve_coord(scenario, active.target_hex)?,
            radius_hexes: active.radius_hexes,
        }),
        None => None,
    };
    Ok(DetailedAirWingView {
        air_wing_id: air_wing_id.clone(),
        unit_type_id: air_wing.unit_type_id.clone(),
        owner_nation: air_wing.owner_nation.clone(),
        command_node_id: air_wing.command_node_id.clone(),
        airfield_hex: resolve_coord(scenario, air_wing.airfield_hex)?,
        strength_bps: air_wing.strength_bps,
        veterancy_xp: air_wing.veterancy.get(),
        veterancy_tier: air_wing.veterancy.tier(),
        refit_tier: air_wing.refit_tier,
        directive,
        has_acted: air_wing.has_acted,
    })
}

/// Projects an on-map `FieldHq` [`CommandNodeState`] into a detailed [`FieldHqView`].
pub(crate) fn to_field_hq_view(
    node_id: &CommandNodeId,
    node: &CommandNodeState,
) -> Option<FieldHqView> {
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
        hex: resolve_coord(scenario, attachment.hex)?,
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
        hex: resolve_coord(scenario, hex)?,
        strength_bps: unit.strength_bps,
        entrenchment: unit.entrenchment,
    }))
}

/// Projects a [`PortShipState`] into a redacted [`SpottedPortShipView`].
pub(crate) fn to_spotted_port_ship(
    scenario: &StaticScenario,
    ship_id: &ShipId,
    ship: &PortShipState,
) -> Result<SpottedPortShipView, FowError> {
    Ok(SpottedPortShipView {
        ship_id: ship_id.clone(),
        unit_type_id: ship.unit_type_id.clone(),
        owner_nation: ship.owner_nation.clone(),
        port_hex: resolve_coord(scenario, ship.port_hex)?,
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
        sea_hex: resolve_coord(scenario, task_force.sea_hex)?,
        ship_count,
        ships,
    })
}

/// Projects an [`AirWingState`] into a redacted [`SpottedAirWingView`].
pub(crate) fn to_spotted_air_wing(
    scenario: &StaticScenario,
    air_wing_id: &AirWingId,
    air_wing: &AirWingState,
) -> Result<SpottedAirWingView, FowError> {
    Ok(SpottedAirWingView {
        air_wing_id: air_wing_id.clone(),
        unit_type_id: air_wing.unit_type_id.clone(),
        owner_nation: air_wing.owner_nation.clone(),
        airfield_hex: resolve_coord(scenario, air_wing.airfield_hex)?,
        strength_bps: air_wing.strength_bps,
    })
}

/// Projects an on-map `FieldHq` [`CommandNodeState`] into a redacted [`SpottedFieldHqView`].
pub(crate) fn to_spotted_field_hq(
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
        target_hex: resolve_coord(scenario, support.target_hex)?,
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
fn to_power_economy_view(state: &PowerEconomyState) -> Result<PowerEconomyView, FowError> {
    let mut materials = BTreeMap::new();
    for (material_id, &quantity) in &state.materials {
        materials.insert(material_id.clone(), wrap_safe_i64(quantity)?);
    }
    Ok(PowerEconomyView {
        materials,
        fuel: wrap_safe_i64(state.fuel)?,
        manpower: wrap_safe_i64(state.manpower)?,
        available_ic: wrap_safe_i64(state.available_ic)?,
        last_ic_headroom_bps: state.last_ic_headroom_bps,
    })
}

/// Projects a [`ProductionQueueItem`] into a [`ProductionQueueItemView`].
fn to_production_queue_item_view(
    scenario: &StaticScenario,
    item: &ProductionQueueItem,
) -> Result<ProductionQueueItemView, FowError> {
    Ok(ProductionQueueItemView {
        unit_type_id: item.unit_type_id.clone(),
        target_hex: resolve_coord(scenario, item.target_hex)?,
        command_node_id: item.command_node_id.clone(),
        owner_nation: item.owner_nation.clone(),
        remaining_ic: wrap_safe_i64(item.remaining_ic)?,
        total_ic: wrap_safe_i64(item.total_ic)?,
    })
}

/// Projects allowlisted diplomacy for either a faction (`Some(side)`) or unmasked observer (`None`).
pub(crate) fn build_diplomacy_view(
    world: &WorldState,
    viewing_side: Option<&SideId>,
) -> Result<FowDiplomacyView, FowError> {
    let scenario = world.static_scenario();
    let diplomacy = world.diplomacy_weather();

    let mut major_powers = BTreeMap::new();
    for (power_id, power) in &diplomacy.major_powers {
        let include_private = viewing_side.is_none_or(|side| &power.side_id == side);
        major_powers.insert(
            power_id.clone(),
            MajorPowerPublicView {
                side_id: power.side_id.clone(),
                belligerent: power.belligerent,
                capitulated: power.capitulated,
                capital_hex: resolve_coord(scenario, power.capital_hex)?,
                morale_bps: include_private.then_some(power.morale_bps),
                mobilization_bps: include_private.then_some(power.mobilization_bps),
            },
        );
    }

    let mut minor_nations = BTreeMap::new();
    for (minor_id, minor) in &diplomacy.minor_nations {
        let include_private = viewing_side.is_none_or(|side| &minor.side_id == side);
        minor_nations.insert(
            minor_id.clone(),
            MinorNationPublicView {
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
                capital_hex: resolve_coord(scenario, minor.capital_hex)?,
                morale_bps: include_private.then_some(minor.morale_bps),
                mobilization_bps: include_private.then_some(minor.mobilization_bps),
            },
        );
    }

    let mut pending_decisions = BTreeMap::new();
    for (event_id, power_id) in &diplomacy.pending_decisions {
        let include = viewing_side.is_none_or(|side| is_power_on_side(world, power_id, side));
        if include {
            pending_decisions.insert(event_id.clone(), power_id.clone());
        }
    }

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

    let mut stockpiles = BTreeMap::new();
    for (power_id, state) in &economy.stockpiles {
        if include_power(power_id) {
            stockpiles.insert(power_id.clone(), to_power_economy_view(state)?);
        }
    }

    let mut unlocked_tech_tier = BTreeMap::new();
    for (power_id, tracks) in &economy.unlocked_tech_tier {
        if include_power(power_id) {
            unlocked_tech_tier.insert(power_id.clone(), tracks.clone());
        }
    }

    let mut tech_progress_ic = BTreeMap::new();
    for (power_id, tracks) in &economy.tech_progress_ic {
        if include_power(power_id) {
            let mut wrapped_tracks = BTreeMap::new();
            for (track_id, &progress) in tracks {
                wrapped_tracks.insert(track_id.clone(), wrap_safe_i64(progress)?);
            }
            tech_progress_ic.insert(power_id.clone(), wrapped_tracks);
        }
    }

    let mut production_queue = BTreeMap::new();
    for (power_id, queue) in &economy.production_queue {
        if include_power(power_id) {
            let mut projected_queue = Vec::with_capacity(queue.len());
            for item in queue {
                projected_queue.push(to_production_queue_item_view(scenario, item)?);
            }
            production_queue.insert(power_id.clone(), projected_queue);
        }
    }

    let mut convoy_interdiction_bps = BTreeMap::new();
    for (route_id, &interdiction_bps) in &economy.convoy_interdiction_bps {
        let include_route = viewing_side.is_none_or(|side| {
            scenario
                .convoy_routes()
                .get(route_id)
                .is_some_and(|route| is_power_on_side(world, &route.sender, side))
        });
        if include_route {
            convoy_interdiction_bps.insert(route_id.clone(), interdiction_bps);
        }
    }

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
    visibility: HexVisibility,
    viewing_side: Option<&SideId>,
) -> Result<FowHexView, FowError> {
    let scenario = world.static_scenario();
    let coord = resolve_coord(scenario, hex_id)?;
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

    if viewing_side.is_none() {
        return Ok(FowHexView {
            hex_id,
            coord,
            visibility: HexVisibility::Persistent,
            owner,
            supply_level: Some(dynamic_hex.supply_level),
            infra_damage: Some(dynamic_hex.infra_damage),
            air_interdiction: Some(dynamic_hex.air_interdiction),
            fort_level: Some(dynamic_hex.fort_level),
            civilian_factories: Some(dynamic_hex.civilian_factories),
            military_factories: Some(dynamic_hex.military_factories),
            mine_developed: Some(dynamic_hex.mine_developed),
        });
    }

    let side_is_own_active = viewing_side.is_some_and(|side| {
        owner
            .as_ref()
            .is_some_and(|nation| is_nation_active_on_side(world, nation, side))
    });
    let show_visible_fields = side_is_own_active || visibility.is_visible();

    Ok(FowHexView {
        hex_id,
        coord,
        visibility,
        owner,
        supply_level: side_is_own_active.then_some(dynamic_hex.supply_level),
        infra_damage: show_visible_fields.then_some(dynamic_hex.infra_damage),
        air_interdiction: show_visible_fields.then_some(dynamic_hex.air_interdiction),
        fort_level: show_visible_fields.then_some(dynamic_hex.fort_level),
        civilian_factories: show_visible_fields.then_some(dynamic_hex.civilian_factories),
        military_factories: show_visible_fields.then_some(dynamic_hex.military_factories),
        mine_developed: show_visible_fields.then_some(dynamic_hex.mine_developed),
    })
}

/// Projects friendly active command nodes and entity maps for `side`.
pub(crate) struct FriendlyEntitiesProjection {
    pub(crate) command_nodes: BTreeMap<CommandNodeId, CommandNodeState>,
    pub(crate) ground_units: BTreeMap<UnitId, DetailedGroundUnitView>,
    pub(crate) port_ships: BTreeMap<ShipId, DetailedPortShipView>,
    pub(crate) task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>,
    pub(crate) air_wings: BTreeMap<AirWingId, DetailedAirWingView>,
    pub(crate) fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
}

/// Builds all friendly active entity maps for `side` (`side_id == side && spawned && !capitulated`).
pub(crate) fn build_friendly_entities(
    world: &WorldState,
    side: &SideId,
) -> Result<FriendlyEntitiesProjection, FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();

    let mut command_nodes = BTreeMap::new();
    for (node_id, node) in &entities.command_nodes {
        if is_power_active_on_side(world, &node.major_power_id, side) {
            command_nodes.insert(node_id.clone(), node.clone());
        }
    }

    let mut ground_units = BTreeMap::new();
    for (unit_id, unit) in &entities.ground_units {
        if is_nation_active_on_side(world, &unit.owner_nation, side) {
            ground_units.insert(
                unit_id.clone(),
                to_detailed_ground_unit(scenario, unit_id, unit)?,
            );
        }
    }

    let mut port_ships = BTreeMap::new();
    for (ship_id, ship) in &entities.port_ships {
        if is_nation_active_on_side(world, &ship.owner_nation, side) {
            port_ships.insert(
                ship_id.clone(),
                to_detailed_port_ship(scenario, ship_id, ship)?,
            );
        }
    }

    let mut task_forces = BTreeMap::new();
    for (task_force_id, task_force) in &entities.task_forces {
        if is_nation_active_on_side(world, &task_force.owner_nation, side) {
            task_forces.insert(
                task_force_id.clone(),
                to_detailed_task_force(scenario, task_force_id, task_force)?,
            );
        }
    }

    let mut air_wings = BTreeMap::new();
    for (air_wing_id, air_wing) in &entities.air_wings {
        if is_nation_active_on_side(world, &air_wing.owner_nation, side) {
            air_wings.insert(
                air_wing_id.clone(),
                to_detailed_air_wing(scenario, air_wing_id, air_wing)?,
            );
        }
    }

    let mut fixed_attachments = BTreeMap::new();
    for (attachment_id, attachment) in &entities.fixed_attachments {
        if is_power_active_on_side(world, &attachment.owner_power, side) {
            fixed_attachments.insert(
                attachment_id.clone(),
                to_fixed_attachment_view(scenario, attachment)?,
            );
        }
    }

    Ok(FriendlyEntitiesProjection {
        command_nodes,
        ground_units,
        port_ships,
        task_forces,
        air_wings,
        fixed_attachments,
    })
}

/// Builds a full-map allowlist [`FowView`] for `visibility.side_id()` stamped with `state_revision`.
pub(crate) fn build_fow_view(
    world: &WorldState,
    visibility: &SideVisibility,
    state_revision: u32,
) -> Result<FowView, FowError> {
    let scenario = world.static_scenario();
    let viewing_side = visibility.side_id();
    let turn_meta = world.turn_meta();
    let entities = world.entities();

    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    let mut hexes = Vec::new();
    for raw_hex_id in 0..total_hexes {
        let hex_id = HexId(raw_hex_id);
        let hex_visibility = visibility.visibility_of(hex_id);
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

    let friendly = build_friendly_entities(world, viewing_side)?;

    let mut spotted_ground_units = BTreeMap::new();
    for (unit_id, unit) in &entities.ground_units {
        if let GroundUnitLocation::LandHex { hex } = unit.location
            && is_non_friendly_active_nation(world, &unit.owner_nation, viewing_side)
            && visibility.is_visible(hex)
            && let Some(spotted) = to_spotted_ground_unit(scenario, unit_id, unit)?
        {
            spotted_ground_units.insert(unit_id.clone(), spotted);
        }
    }

    let mut spotted_port_ships = BTreeMap::new();
    for (ship_id, ship) in &entities.port_ships {
        if is_non_friendly_active_nation(world, &ship.owner_nation, viewing_side)
            && visibility.is_visible(ship.port_hex)
        {
            spotted_port_ships.insert(
                ship_id.clone(),
                to_spotted_port_ship(scenario, ship_id, ship)?,
            );
        }
    }

    let mut spotted_task_forces = BTreeMap::new();
    for (task_force_id, task_force) in &entities.task_forces {
        if is_non_friendly_active_nation(world, &task_force.owner_nation, viewing_side)
            && visibility.is_visible(task_force.sea_hex)
        {
            spotted_task_forces.insert(
                task_force_id.clone(),
                to_spotted_task_force(scenario, task_force_id, task_force)?,
            );
        }
    }

    let mut spotted_air_wings = BTreeMap::new();
    for (air_wing_id, air_wing) in &entities.air_wings {
        if is_non_friendly_active_nation(world, &air_wing.owner_nation, viewing_side)
            && visibility.is_visible(air_wing.airfield_hex)
        {
            spotted_air_wings.insert(
                air_wing_id.clone(),
                to_spotted_air_wing(scenario, air_wing_id, air_wing)?,
            );
        }
    }

    let mut spotted_field_hqs = BTreeMap::new();
    for (node_id, node) in &entities.command_nodes {
        if let CommandNodeKind::FieldHq { hex } = node.kind
            && is_non_friendly_active_power(world, &node.major_power_id, viewing_side)
            && let Ok(hex_id) = scenario.hex_id(hex)
            && visibility.is_visible(hex_id)
            && let Some(spotted) = to_spotted_field_hq(node_id, node)
        {
            spotted_field_hqs.insert(node_id.clone(), spotted);
        }
    }

    let mut spotted_fixed_attachments = BTreeMap::new();
    for (attachment_id, attachment) in &entities.fixed_attachments {
        if is_non_friendly_active_power(world, &attachment.owner_power, viewing_side)
            && visibility.is_visible(attachment.hex)
        {
            spotted_fixed_attachments.insert(
                attachment_id.clone(),
                to_fixed_attachment_view(scenario, attachment)?,
            );
        }
    }

    Ok(FowView {
        viewing_side: viewing_side.clone(),
        turn: turn_meta.turn,
        active_side: turn_meta.active_side,
        active_power: turn_meta.active_power.clone(),
        victor: turn_meta.victor,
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
        spotted_ground_units,
        spotted_port_ships,
        spotted_task_forces,
        spotted_air_wings,
        spotted_field_hqs,
        spotted_fixed_attachments,
    })
}

/// Builds a full-map unmasked [`ObserverView`] stamped with `state_revision`.
pub(crate) fn build_observer_view(
    world: &WorldState,
    state_revision: u32,
) -> Result<ObserverView, FowError> {
    let scenario = world.static_scenario();
    let turn_meta = world.turn_meta();
    let entities = world.entities();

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

    let mut ground_units = BTreeMap::new();
    for (unit_id, unit) in &entities.ground_units {
        ground_units.insert(
            unit_id.clone(),
            to_detailed_ground_unit(scenario, unit_id, unit)?,
        );
    }

    let mut port_ships = BTreeMap::new();
    for (ship_id, ship) in &entities.port_ships {
        port_ships.insert(
            ship_id.clone(),
            to_detailed_port_ship(scenario, ship_id, ship)?,
        );
    }

    let mut task_forces = BTreeMap::new();
    for (task_force_id, task_force) in &entities.task_forces {
        task_forces.insert(
            task_force_id.clone(),
            to_detailed_task_force(scenario, task_force_id, task_force)?,
        );
    }

    let mut air_wings = BTreeMap::new();
    for (air_wing_id, air_wing) in &entities.air_wings {
        air_wings.insert(
            air_wing_id.clone(),
            to_detailed_air_wing(scenario, air_wing_id, air_wing)?,
        );
    }

    let mut fixed_attachments = BTreeMap::new();
    for (attachment_id, attachment) in &entities.fixed_attachments {
        fixed_attachments.insert(
            attachment_id.clone(),
            to_fixed_attachment_view(scenario, attachment)?,
        );
    }

    Ok(ObserverView {
        turn: turn_meta.turn,
        active_side: turn_meta.active_side,
        active_power: turn_meta.active_power.clone(),
        victor: turn_meta.victor,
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
/// diplomacy major-power state and command-node ownership metadata.
pub(crate) fn validate_theater_scope(
    major_powers: &BTreeMap<MajorPowerId, MajorPowerPublicView>,
    command_node_meta: &BTreeMap<CommandNodeId, (MajorPowerId, CommandNodeKind)>,
    side: &SideId,
    major_power_id: &MajorPowerId,
    theater_node_id: &CommandNodeId,
) -> Result<(), FowError> {
    let power = major_powers.get(major_power_id).ok_or_else(|| {
        FowError::new(
            FowErrorCode::UnknownPower,
            "major power does not exist in world state",
        )
    })?;
    if &power.side_id != side {
        return Err(FowError::new(
            FowErrorCode::OwnershipMismatch,
            "major power does not belong to requested viewing side",
        ));
    }
    if power.capitulated {
        return Err(FowError::new(
            FowErrorCode::InactiveSide,
            "capitulated major power cannot project theater slice",
        ));
    }
    let (owner_power, node_kind) = command_node_meta.get(theater_node_id).ok_or_else(|| {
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

/// Validates steps 3–6 of [`TheaterFowSlice`] authorization precedence directly on live `WorldState`.
pub(crate) fn validate_theater_scope_live(
    world: &WorldState,
    side: &SideId,
    major_power_id: &MajorPowerId,
    theater_node_id: &CommandNodeId,
) -> Result<(), FowError> {
    let power = world
        .diplomacy_weather()
        .major_powers
        .get(major_power_id)
        .ok_or_else(|| {
            FowError::new(
                FowErrorCode::UnknownPower,
                "major power does not exist in world state",
            )
        })?;
    if &power.side_id != side {
        return Err(FowError::new(
            FowErrorCode::OwnershipMismatch,
            "major power does not belong to requested viewing side",
        ));
    }
    if power.capitulated {
        return Err(FowError::new(
            FowErrorCode::InactiveSide,
            "capitulated major power cannot project theater slice",
        ));
    }
    let node = world
        .entities()
        .command_nodes
        .get(theater_node_id)
        .ok_or_else(|| {
            FowError::new(
                FowErrorCode::UnknownCommandNode,
                "theater command node does not exist",
            )
        })?;
    if &node.major_power_id != major_power_id {
        return Err(FowError::new(
            FowErrorCode::OwnershipMismatch,
            "theater command node is not owned by requested major power",
        ));
    }
    if !matches!(node.kind, CommandNodeKind::TheaterBranchCommand) {
        return Err(FowError::new(
            FowErrorCode::InvalidCommandNodeKind,
            "requested command node is not a TheaterBranchCommand",
        ));
    }
    Ok(())
}

/// Borrowed theater subtree entity collections used to derive dynamic AO anchors.
struct TheaterSubtreeRefs<'a> {
    command_nodes: &'a BTreeMap<CommandNodeId, CommandNodeState>,
    ground_units: &'a BTreeMap<UnitId, DetailedGroundUnitView>,
    port_ships: &'a BTreeMap<ShipId, DetailedPortShipView>,
    task_forces: &'a BTreeMap<TaskForceId, DetailedTaskForceView>,
    air_wings: &'a BTreeMap<AirWingId, DetailedAirWingView>,
}

/// Collects `(anchor_coord, base_radius)` pairs across all subtree Field HQs, ground units, port
/// ships, task forces, air wings, and queued production items.
fn collect_theater_anchors(
    fow_view: &FowView,
    scenario: &StaticScenario,
    major_power_id: &MajorPowerId,
    subtree: &TheaterSubtreeRefs<'_>,
) -> Vec<(HexCoord, u8)> {
    let mut anchors = Vec::new();

    for node in subtree.command_nodes.values() {
        if let CommandNodeKind::FieldHq { hex } = node.kind {
            anchors.push((hex, FIELD_HQ_SENSOR_RANGE));
        }
    }

    for unit in subtree.ground_units.values() {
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

    for ship in subtree.port_ships.values() {
        let base_radius = scenario
            .effective_naval_stats(&ship.unit_type_id, ship.refit_tier)
            .map_or(0, |stats| stats.sensor_range);
        anchors.push((ship.port_hex, base_radius));
    }

    for task_force in subtree.task_forces.values() {
        let base_radius = task_force
            .ships
            .iter()
            .filter_map(|ship| {
                scenario
                    .effective_naval_stats(&ship.unit_type_id, ship.refit_tier)
                    .ok()
                    .map(|stats| stats.sensor_range)
            })
            .max()
            .unwrap_or(0);
        anchors.push((task_force.sea_hex, base_radius));
    }

    for air_wing in subtree.air_wings.values() {
        let base_radius = scenario
            .effective_air_stats(&air_wing.unit_type_id, air_wing.refit_tier)
            .map_or(0, |stats| stats.sensor_range);
        anchors.push((air_wing.airfield_hex, base_radius));
    }

    if let Some(queue) = fow_view.economy.production_queue.get(major_power_id) {
        for item in queue {
            if subtree.command_nodes.contains_key(&item.command_node_id) {
                anchors.push((item.target_hex, 0));
            }
        }
    }

    anchors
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
    let mut subtree_command_nodes = BTreeMap::new();
    for (node_id, node) in &fow_view.friendly_command_nodes {
        let is_target_theater = node_id == theater_node_id;
        let is_direct_child_hq = matches!(node.kind, CommandNodeKind::FieldHq { .. })
            && node.parent.as_ref() == Some(theater_node_id);
        if is_target_theater || is_direct_child_hq {
            subtree_command_nodes.insert(node_id.clone(), node.clone());
        }
    }

    let subtree_ground_units: BTreeMap<UnitId, DetailedGroundUnitView> = fow_view
        .friendly_ground_units
        .iter()
        .filter(|(_, unit)| subtree_command_nodes.contains_key(&unit.command_node_id))
        .map(|(id, unit)| (id.clone(), unit.clone()))
        .collect();
    let subtree_port_ships: BTreeMap<ShipId, DetailedPortShipView> = fow_view
        .friendly_port_ships
        .iter()
        .filter(|(_, ship)| subtree_command_nodes.contains_key(&ship.command_node_id))
        .map(|(id, ship)| (id.clone(), ship.clone()))
        .collect();
    let subtree_task_forces: BTreeMap<TaskForceId, DetailedTaskForceView> = fow_view
        .friendly_task_forces
        .iter()
        .filter(|(_, task_force)| subtree_command_nodes.contains_key(&task_force.command_node_id))
        .map(|(id, task_force)| (id.clone(), task_force.clone()))
        .collect();
    let subtree_air_wings: BTreeMap<AirWingId, DetailedAirWingView> = fow_view
        .friendly_air_wings
        .iter()
        .filter(|(_, air_wing)| subtree_command_nodes.contains_key(&air_wing.command_node_id))
        .map(|(id, air_wing)| (id.clone(), air_wing.clone()))
        .collect();

    let subtree_refs = TheaterSubtreeRefs {
        command_nodes: &subtree_command_nodes,
        ground_units: &subtree_ground_units,
        port_ships: &subtree_port_ships,
        task_forces: &subtree_task_forces,
        air_wings: &subtree_air_wings,
    };
    let anchors = collect_theater_anchors(fow_view, scenario, major_power_id, &subtree_refs);

    let margin = ao_margin_hexes.unwrap_or(DEFAULT_THEATER_AO_MARGIN_HEXES);
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let mut ao_hex_set: BTreeSet<HexId> = BTreeSet::new();
    let mut bounds: Option<HexRect> = None;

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
                bounds = Some(match bounds {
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
                });
            },
        );
    }

    let coord_in_ao = |coord: HexCoord| {
        coord
            .checked_to_hex_id(map_width, map_height)
            .is_some_and(|hex_id| ao_hex_set.contains(&hex_id))
    };

    let hexes: Vec<FowHexView> = fow_view
        .hexes
        .iter()
        .filter(|entry| ao_hex_set.contains(&entry.hex_id))
        .cloned()
        .collect();

    let mut weather_zones = BTreeMap::new();
    for entry in &hexes {
        if let Ok(static_hex) = scenario.static_hex(entry.hex_id)
            && let Ok(zone_id) = scenario.weather_zone_for_slot(static_hex.weather_zone)
            && let Some(&weather_state) = fow_view.weather_zones.get(zone_id)
        {
            weather_zones.insert(zone_id.clone(), weather_state);
        }
    }

    let allied_in_ao_ground_units: BTreeMap<UnitId, DetailedGroundUnitView> = fow_view
        .friendly_ground_units
        .iter()
        .filter(|(unit_id, unit)| {
            !subtree_ground_units.contains_key(*unit_id)
                && matches!(
                    unit.location,
                    GroundUnitLocationView::LandHex { coord } if coord_in_ao(coord)
                )
        })
        .map(|(id, unit)| (id.clone(), unit.clone()))
        .collect();

    let friendly_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView> = fow_view
        .friendly_fixed_attachments
        .iter()
        .filter(|(_, attachment)| coord_in_ao(attachment.hex))
        .map(|(id, attachment)| (id.clone(), attachment.clone()))
        .collect();

    let spotted_ground_units = fow_view
        .spotted_ground_units
        .iter()
        .filter(|(_, unit)| coord_in_ao(unit.hex))
        .map(|(id, unit)| (id.clone(), unit.clone()))
        .collect();
    let spotted_port_ships = fow_view
        .spotted_port_ships
        .iter()
        .filter(|(_, ship)| coord_in_ao(ship.port_hex))
        .map(|(id, ship)| (id.clone(), ship.clone()))
        .collect();
    let spotted_task_forces = fow_view
        .spotted_task_forces
        .iter()
        .filter(|(_, task_force)| coord_in_ao(task_force.sea_hex))
        .map(|(id, task_force)| (id.clone(), task_force.clone()))
        .collect();
    let spotted_air_wings = fow_view
        .spotted_air_wings
        .iter()
        .filter(|(_, air_wing)| coord_in_ao(air_wing.airfield_hex))
        .map(|(id, air_wing)| (id.clone(), air_wing.clone()))
        .collect();
    let spotted_field_hqs = fow_view
        .spotted_field_hqs
        .iter()
        .filter(|(_, field_hq)| coord_in_ao(field_hq.hex))
        .map(|(id, field_hq)| (id.clone(), field_hq.clone()))
        .collect();
    let spotted_fixed_attachments = fow_view
        .spotted_fixed_attachments
        .iter()
        .filter(|(_, attachment)| coord_in_ao(attachment.hex))
        .map(|(id, attachment)| (id.clone(), attachment.clone()))
        .collect();

    TheaterFowSlice {
        viewing_side: fow_view.viewing_side.clone(),
        major_power_id: major_power_id.clone(),
        theater_node_id: theater_node_id.clone(),
        turn: fow_view.turn,
        active_side: fow_view.active_side,
        active_power: fow_view.active_power.clone(),
        victor: fow_view.victor,
        state_revision: fow_view.state_revision,
        ao_bounds: bounds,
        weather_zones,
        diplomacy: fow_view.diplomacy.clone(),
        subtree_command_nodes,
        subtree_ground_units,
        subtree_port_ships,
        subtree_task_forces,
        subtree_air_wings,
        allied_in_ao_ground_units,
        friendly_fixed_attachments,
        hexes,
        spotted_ground_units,
        spotted_port_ships,
        spotted_task_forces,
        spotted_air_wings,
        spotted_field_hqs,
        spotted_fixed_attachments,
    }
}

/// Enumerates `(ChunkId, chunk_x, chunk_y)` intersecting `viewport` in row-major order, returning
/// an empty vector for inverted or completely off-map rectangles (matching `query_viewport_chunks`).
pub(crate) fn viewport_chunk_coords(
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
    let chunk_cols = scenario.chunk_cols();

    let mut chunks = Vec::new();
    for chunk_y in min_chunk_y..=max_chunk_y {
        for chunk_x in min_chunk_x..=max_chunk_x {
            let chunk_id = ChunkId(u32::from(chunk_y) * u32::from(chunk_cols) + u32::from(chunk_x));
            chunks.push((chunk_id, chunk_x, chunk_y));
        }
    }
    chunks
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

    let (owner_nation, subordinate_hex_id): (&NationId, HexId) = match &link.subordinate {
        CommandableEntityRef::GroundUnit { id } => {
            let Some(unit) = entities.ground_units.get(id) else {
                return Ok(None);
            };
            let GroundUnitLocation::LandHex { hex } = unit.location else {
                return Ok(None);
            };
            (&unit.owner_nation, hex)
        }
        CommandableEntityRef::PortShip { id } => {
            let Some(ship) = entities.port_ships.get(id) else {
                return Ok(None);
            };
            (&ship.owner_nation, ship.port_hex)
        }
        CommandableEntityRef::TaskForce { id } => {
            let Some(task_force) = entities.task_forces.get(id) else {
                return Ok(None);
            };
            (&task_force.owner_nation, task_force.sea_hex)
        }
        CommandableEntityRef::AirWing { id } => {
            let Some(air_wing) = entities.air_wings.get(id) else {
                return Ok(None);
            };
            (&air_wing.owner_nation, air_wing.airfield_hex)
        }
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
        subordinate_hex: resolve_coord(scenario, subordinate_hex_id)?,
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

/// Projects entity vectors and command links strictly within one `16x16` chunk from `WorldState`.
fn project_live_chunk_bucket(
    world: &WorldState,
    chunk_id: ChunkId,
    chunk_revision: u32,
    visibility: Option<&SideVisibility>,
) -> Result<FrozenChunkBucket, FowError> {
    let scenario = world.static_scenario();
    let entities = world.entities();
    let viewing_side = visibility.map(SideVisibility::side_id);

    let mut bucket = FrozenChunkBucket {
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
    };

    let Some(dynamic_chunk) = world.dynamic_chunk(chunk_id) else {
        return Ok(bucket);
    };

    for unit_id in dynamic_chunk.ground_units {
        let Some(unit) = entities.ground_units.get(unit_id) else {
            continue;
        };
        let GroundUnitLocation::LandHex { hex } = unit.location else {
            continue;
        };
        match (viewing_side, visibility) {
            (None, _) => {
                bucket
                    .detailed_ground_units
                    .push(to_detailed_ground_unit(scenario, unit_id, unit)?);
            }
            (Some(side), Some(vis)) => {
                if is_nation_active_on_side(world, &unit.owner_nation, side) {
                    bucket
                        .detailed_ground_units
                        .push(to_detailed_ground_unit(scenario, unit_id, unit)?);
                } else if is_non_friendly_active_nation(world, &unit.owner_nation, side)
                    && vis.is_visible(hex)
                    && let Some(spotted) = to_spotted_ground_unit(scenario, unit_id, unit)?
                {
                    bucket.spotted_ground_units.push(spotted);
                }
            }
            _ => {}
        }
    }

    for ship_id in dynamic_chunk.port_ships {
        let Some(ship) = entities.port_ships.get(ship_id) else {
            continue;
        };
        match (viewing_side, visibility) {
            (None, _) => {
                bucket
                    .detailed_port_ships
                    .push(to_detailed_port_ship(scenario, ship_id, ship)?);
            }
            (Some(side), Some(vis)) => {
                if is_nation_active_on_side(world, &ship.owner_nation, side) {
                    bucket
                        .detailed_port_ships
                        .push(to_detailed_port_ship(scenario, ship_id, ship)?);
                } else if is_non_friendly_active_nation(world, &ship.owner_nation, side)
                    && vis.is_visible(ship.port_hex)
                {
                    bucket
                        .spotted_port_ships
                        .push(to_spotted_port_ship(scenario, ship_id, ship)?);
                }
            }
            _ => {}
        }
    }

    for task_force_id in dynamic_chunk.task_forces {
        let Some(task_force) = entities.task_forces.get(task_force_id) else {
            continue;
        };
        match (viewing_side, visibility) {
            (None, _) => {
                bucket.detailed_task_forces.push(to_detailed_task_force(
                    scenario,
                    task_force_id,
                    task_force,
                )?);
            }
            (Some(side), Some(vis)) => {
                if is_nation_active_on_side(world, &task_force.owner_nation, side) {
                    bucket.detailed_task_forces.push(to_detailed_task_force(
                        scenario,
                        task_force_id,
                        task_force,
                    )?);
                } else if is_non_friendly_active_nation(world, &task_force.owner_nation, side)
                    && vis.is_visible(task_force.sea_hex)
                {
                    bucket.spotted_task_forces.push(to_spotted_task_force(
                        scenario,
                        task_force_id,
                        task_force,
                    )?);
                }
            }
            _ => {}
        }
    }

    for air_wing_id in dynamic_chunk.air_wings {
        let Some(air_wing) = entities.air_wings.get(air_wing_id) else {
            continue;
        };
        match (viewing_side, visibility) {
            (None, _) => {
                bucket.detailed_air_wings.push(to_detailed_air_wing(
                    scenario,
                    air_wing_id,
                    air_wing,
                )?);
            }
            (Some(side), Some(vis)) => {
                if is_nation_active_on_side(world, &air_wing.owner_nation, side) {
                    bucket.detailed_air_wings.push(to_detailed_air_wing(
                        scenario,
                        air_wing_id,
                        air_wing,
                    )?);
                } else if is_non_friendly_active_nation(world, &air_wing.owner_nation, side)
                    && vis.is_visible(air_wing.airfield_hex)
                {
                    bucket.spotted_air_wings.push(to_spotted_air_wing(
                        scenario,
                        air_wing_id,
                        air_wing,
                    )?);
                }
            }
            _ => {}
        }
    }

    for node_id in dynamic_chunk.field_hqs {
        let Some(node) = entities.command_nodes.get(node_id) else {
            continue;
        };
        let CommandNodeKind::FieldHq { hex } = node.kind else {
            continue;
        };
        match (viewing_side, visibility) {
            (None, _) => {
                if let Some(view) = to_field_hq_view(node_id, node) {
                    bucket.detailed_field_hqs.push(view);
                }
            }
            (Some(side), Some(vis)) => {
                if is_power_active_on_side(world, &node.major_power_id, side) {
                    if let Some(view) = to_field_hq_view(node_id, node) {
                        bucket.detailed_field_hqs.push(view);
                    }
                } else if is_non_friendly_active_power(world, &node.major_power_id, side)
                    && let Ok(hex_id) = scenario.hex_id(hex)
                    && vis.is_visible(hex_id)
                    && let Some(spotted) = to_spotted_field_hq(node_id, node)
                {
                    bucket.spotted_field_hqs.push(spotted);
                }
            }
            _ => {}
        }
    }

    for attachment_id in dynamic_chunk.fixed_attachments {
        let Some(attachment) = entities.fixed_attachments.get(attachment_id) else {
            continue;
        };
        match (viewing_side, visibility) {
            (None, _) => {
                bucket
                    .detailed_fixed_attachments
                    .push(to_fixed_attachment_view(scenario, attachment)?);
            }
            (Some(side), Some(vis)) => {
                if is_power_active_on_side(world, &attachment.owner_power, side) {
                    bucket
                        .detailed_fixed_attachments
                        .push(to_fixed_attachment_view(scenario, attachment)?);
                } else if is_non_friendly_active_power(world, &attachment.owner_power, side)
                    && vis.is_visible(attachment.hex)
                {
                    bucket
                        .spotted_fixed_attachments
                        .push(to_fixed_attachment_view(scenario, attachment)?);
                }
            }
            _ => {}
        }
    }

    for link in dynamic_chunk.command_links {
        if let Some(projected_link) = project_command_link(world, link, viewing_side)? {
            bucket.command_links.push(projected_link);
        }
    }

    Ok(bucket)
}

/// Captures frozen per-chunk entity buckets and command links across the map for `Stage2Strategic`.
pub(crate) fn capture_frozen_chunk_buckets(
    world: &WorldState,
    visibility: &SideVisibility,
    chunk_revisions: &[u32],
) -> Result<Vec<FrozenChunkBucket>, FowError> {
    let scenario = world.static_scenario();
    let chunk_count = usize::from(scenario.chunk_cols()) * usize::from(scenario.chunk_rows());
    let mut buckets = Vec::with_capacity(chunk_count);
    for chunk_index in 0..chunk_count {
        let chunk_id_u32 = u32::try_from(chunk_index).map_err(|_| {
            FowError::new(
                FowErrorCode::IntegerOverflow,
                "chunk index exceeded u32 bounds",
            )
        })?;
        let chunk_revision = chunk_revisions.get(chunk_index).copied().unwrap_or(1);
        buckets.push(project_live_chunk_bucket(
            world,
            ChunkId(chunk_id_u32),
            chunk_revision,
            Some(visibility),
        )?);
    }
    Ok(buckets)
}

/// Builds a viewport-bounded [`RenderSlice`] in live faction (`Some(visibility)`) or observer
/// (`None`) mode in `O(viewport_chunks)` time once synced (`CINV-8`).
pub(crate) fn build_live_render_slice(
    world: &WorldState,
    visibility: Option<&SideVisibility>,
    state_revision: u32,
    chunk_revisions: &[u32],
    viewport: HexRect,
) -> Result<RenderSlice, FowError> {
    let scenario = world.static_scenario();
    let turn_meta = world.turn_meta();
    let viewing_side = visibility.map(SideVisibility::side_id);
    let intersecting_chunks = viewport_chunk_coords(scenario, viewport);

    let mut chunks = Vec::with_capacity(intersecting_chunks.len());
    let mut weather_zones: BTreeMap<WeatherZoneId, WeatherState> = BTreeMap::new();
    let mut convoy_routes: BTreeMap<ConvoyRouteId, RenderConvoyRouteView> = BTreeMap::new();
    let mut command_links_map: BTreeMap<
        (CommandNodeId, CommandableEntityRef),
        RenderCommandLinkView,
    > = BTreeMap::new();

    for (chunk_id, chunk_x, chunk_y) in intersecting_chunks {
        let chunk_index = usize::try_from(chunk_id.0).unwrap_or(0);
        let chunk_revision = chunk_revisions.get(chunk_index).copied().unwrap_or(1);
        let bucket = project_live_chunk_bucket(world, chunk_id, chunk_revision, visibility)?;

        for link in bucket.command_links {
            command_links_map.insert((link.hq_id.clone(), link.subordinate.clone()), link);
        }

        if let Some(static_chunk) = scenario.static_chunk_ref(chunk_id) {
            for zone_id in static_chunk.weather_zones {
                if let Some(&state) = world.diplomacy_weather().weather_zones.get(zone_id) {
                    weather_zones.insert(zone_id.clone(), state);
                }
            }
            for route_id in static_chunk.convoy_routes {
                if let Some(route_def) = scenario.convoy_routes().get(route_id) {
                    let include_route = viewing_side
                        .is_none_or(|side| is_power_on_side(world, &route_def.sender, side));
                    if include_route {
                        let interdiction = world
                            .economy()
                            .convoy_interdiction_bps
                            .get(route_id)
                            .copied()
                            .unwrap_or(0);
                        convoy_routes.insert(
                            route_id.clone(),
                            RenderConvoyRouteView {
                                sender: route_def.sender.clone(),
                                receiver: route_def.receiver.clone(),
                                origin_port: route_def.origin_port,
                                dest_port: route_def.dest_port,
                                sea_zone_path: route_def.sea_zone_path.clone(),
                                current_interdiction_bps: interdiction,
                            },
                        );
                    }
                }
            }
        }

        let x_start = chunk_x.saturating_mul(CHUNK_SIZE);
        let x_end = x_start.saturating_add(CHUNK_SIZE).min(scenario.map_width());
        let y_start = chunk_y.saturating_mul(CHUNK_SIZE);
        let y_end = y_start
            .saturating_add(CHUNK_SIZE)
            .min(scenario.map_height());
        let mut hexes = Vec::new();
        for row in y_start..y_end {
            for column in x_start..x_end {
                let coord = HexCoord::new(column, row);
                if let Some(hex_id) =
                    coord.checked_to_hex_id(scenario.map_width(), scenario.map_height())
                {
                    let hex_visibility = visibility
                        .map_or(HexVisibility::Persistent, |vis| vis.visibility_of(hex_id));
                    let fow_hex = project_fow_hex(world, hex_id, hex_visibility, viewing_side)?;
                    hexes.push(build_render_hex_tile(scenario, hex_id, coord, fow_hex)?);
                }
            }
        }

        chunks.push(RenderSliceChunk {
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
        });
    }

    let command_links: Vec<RenderCommandLinkView> = command_links_map.into_values().collect();

    Ok(RenderSlice::new(
        viewing_side.cloned(),
        viewing_side.is_none(),
        turn_meta.turn,
        turn_meta.active_side,
        turn_meta.active_power.clone(),
        turn_meta.victor,
        state_revision,
        viewport,
        chunks,
        weather_zones,
        convoy_routes,
        command_links,
    ))
}

/// Builds a Stage 2 map-frozen [`RenderSlice`] strictly from `frozen_fow`, `StaticScenario`, and
/// `frozen_chunk_buckets` with zero live `WorldState` reads in `O(viewport_chunks)` time (`CINV-8`).
pub(crate) fn build_frozen_stage2_render_slice(
    scenario: &StaticScenario,
    frozen_fow: &FowView,
    frozen_buckets: &[FrozenChunkBucket],
    viewport: HexRect,
) -> Result<RenderSlice, FowError> {
    let intersecting_chunks = viewport_chunk_coords(scenario, viewport);
    let mut chunks = Vec::with_capacity(intersecting_chunks.len());
    let mut weather_zones: BTreeMap<WeatherZoneId, WeatherState> = BTreeMap::new();
    let mut convoy_routes: BTreeMap<ConvoyRouteId, RenderConvoyRouteView> = BTreeMap::new();
    let mut command_links_map: BTreeMap<
        (CommandNodeId, CommandableEntityRef),
        RenderCommandLinkView,
    > = BTreeMap::new();

    for (chunk_id, chunk_x, chunk_y) in intersecting_chunks {
        let chunk_index = usize::try_from(chunk_id.0).unwrap_or(0);
        let bucket = frozen_buckets.get(chunk_index).ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "frozen Stage 2 chunk bucket missing for in-bounds chunk",
            )
        })?;

        for link in &bucket.command_links {
            command_links_map.insert((link.hq_id.clone(), link.subordinate.clone()), link.clone());
        }

        if let Some(static_chunk) = scenario.static_chunk_ref(chunk_id) {
            for zone_id in static_chunk.weather_zones {
                if let Some(&state) = frozen_fow.weather_zones.get(zone_id) {
                    weather_zones.insert(zone_id.clone(), state);
                }
            }
            for route_id in static_chunk.convoy_routes {
                if let Some(route_def) = scenario.convoy_routes().get(route_id)
                    && frozen_fow
                        .diplomacy
                        .major_powers
                        .get(&route_def.sender)
                        .is_some_and(|power| power.side_id == frozen_fow.viewing_side)
                {
                    let interdiction_bps = frozen_fow
                        .economy
                        .convoy_interdiction_bps
                        .get(route_id)
                        .copied()
                        .unwrap_or(0);
                    convoy_routes.insert(
                        route_id.clone(),
                        RenderConvoyRouteView {
                            sender: route_def.sender.clone(),
                            receiver: route_def.receiver.clone(),
                            origin_port: route_def.origin_port,
                            dest_port: route_def.dest_port,
                            sea_zone_path: route_def.sea_zone_path.clone(),
                            current_interdiction_bps: interdiction_bps,
                        },
                    );
                }
            }
        }

        let x_start = chunk_x.saturating_mul(CHUNK_SIZE);
        let x_end = x_start.saturating_add(CHUNK_SIZE).min(scenario.map_width());
        let y_start = chunk_y.saturating_mul(CHUNK_SIZE);
        let y_end = y_start
            .saturating_add(CHUNK_SIZE)
            .min(scenario.map_height());
        let mut hexes = Vec::new();
        for row in y_start..y_end {
            for column in x_start..x_end {
                let coord = HexCoord::new(column, row);
                if let Some(hex_id) =
                    coord.checked_to_hex_id(scenario.map_width(), scenario.map_height())
                {
                    let dynamic_view = frozen_fow.hex_view(hex_id).cloned().unwrap_or(FowHexView {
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
                    });
                    hexes.push(build_render_hex_tile(
                        scenario,
                        hex_id,
                        coord,
                        dynamic_view,
                    )?);
                }
            }
        }

        chunks.push(RenderSliceChunk {
            chunk_id: chunk_id.0,
            chunk_x,
            chunk_y,
            chunk_revision: bucket.chunk_revision,
            hexes,
            detailed_ground_units: bucket.detailed_ground_units.clone(),
            detailed_port_ships: bucket.detailed_port_ships.clone(),
            detailed_task_forces: bucket.detailed_task_forces.clone(),
            detailed_air_wings: bucket.detailed_air_wings.clone(),
            detailed_field_hqs: bucket.detailed_field_hqs.clone(),
            detailed_fixed_attachments: bucket.detailed_fixed_attachments.clone(),
            spotted_ground_units: bucket.spotted_ground_units.clone(),
            spotted_port_ships: bucket.spotted_port_ships.clone(),
            spotted_task_forces: bucket.spotted_task_forces.clone(),
            spotted_air_wings: bucket.spotted_air_wings.clone(),
            spotted_field_hqs: bucket.spotted_field_hqs.clone(),
            spotted_fixed_attachments: bucket.spotted_fixed_attachments.clone(),
        });
    }

    let command_links: Vec<RenderCommandLinkView> = command_links_map.into_values().collect();

    Ok(RenderSlice::new(
        Some(frozen_fow.viewing_side.clone()),
        false,
        frozen_fow.turn,
        frozen_fow.active_side,
        frozen_fow.active_power.clone(),
        frozen_fow.victor,
        frozen_fow.state_revision,
        viewport,
        chunks,
        weather_zones,
        convoy_routes,
        command_links,
    ))
}
