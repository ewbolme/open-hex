//! Two-sub-pass batch hex transfer, pre-indexed attachment/`FieldHq` lookup, and post-transfer
//! evacuation shared by `EventEffect::TransferHexes` and `evaluate_capitulations` (`G-4`, `G-5`,
//! `INV-2`, `INV-4`).

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    AttachmentId, CommandNodeId, CommandNodeKind, CommandableEntityRef, DomainEvent, HexCoord,
    HexId, MajorPowerId, NationId, UnitId, WorldState, can_share_friendly_access,
};

use crate::diplomacy::resolve_active_controller;
use crate::error::{CampaignError, CampaignErrorCode, map_sim_error};
use crate::hex_search::{find_nearest_prioritized_ring_hex, find_nearest_ring_hex};

/// Pre-indexed per-hex lookup tables built once per transfer batch in `O(N_hq + A)`.
pub(crate) struct PreindexedHexAssets {
    /// Active `FieldHq` identifiers keyed by their current [`HexId`] (sorted ascending).
    field_hqs_by_hex: BTreeMap<HexId, Vec<CommandNodeId>>,
    /// Active `FixedAttachmentState` identifiers keyed by [`HexId`] (sorted ascending).
    attachments_by_hex: BTreeMap<HexId, Vec<AttachmentId>>,
}

impl PreindexedHexAssets {
    /// Builds `O(N_hq + A)` per-hex indices across all active `FieldHq`s and fixed attachments.
    pub(crate) fn build(world: &WorldState) -> Result<Self, CampaignError> {
        let scenario = world.static_scenario();
        let mut field_hqs_by_hex: BTreeMap<HexId, Vec<CommandNodeId>> = BTreeMap::new();
        for (node_id, node_state) in &world.entities().command_nodes {
            if let CommandNodeKind::FieldHq { hex } = node_state.kind {
                let hex_id = scenario.hex_id(hex).map_err(map_sim_error)?;
                field_hqs_by_hex
                    .entry(hex_id)
                    .or_default()
                    .push(node_id.clone());
            }
        }

        let mut attachments_by_hex: BTreeMap<HexId, Vec<AttachmentId>> = BTreeMap::new();
        for (attachment_id, attachment_state) in &world.entities().fixed_attachments {
            attachments_by_hex
                .entry(attachment_state.hex)
                .or_default()
                .push(attachment_id.clone());
        }

        Ok(Self {
            field_hqs_by_hex,
            attachments_by_hex,
        })
    }
}

/// Shared batch-wide sets of ground units and `FieldHq`s displaced during Sub-pass A.
#[derive(Default)]
pub(crate) struct DisplacedEntities {
    /// Displaced ground units paired with their pre-transfer coordinates (ordered by `UnitId`).
    pub(crate) ground_units: BTreeMap<UnitId, HexCoord>,
    /// Displaced `FieldHq` nodes paired with their pre-transfer `(HexId, HexCoord)` (ordered by `CommandNodeId`).
    pub(crate) field_hqs: BTreeMap<CommandNodeId, (HexId, HexCoord)>,
}

/// Executes `EventEffect::TransferHexes` atomically using the two-sub-pass batch flow.
pub(crate) fn execute_transfer_hexes_effect(
    world: &mut WorldState,
    hexes: &[HexCoord],
    new_owner: &NationId,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    if !is_transfer_recipient_active(world, new_owner) {
        return Ok(());
    }

    let assets = PreindexedHexAssets::build(world)?;
    let mut displaced = DisplacedEntities::default();
    let mut seen_hexes = BTreeSet::new();
    let mut hex_ids = Vec::with_capacity(hexes.len());
    for coordinate in hexes {
        let hex_id = world
            .static_scenario()
            .hex_id(*coordinate)
            .map_err(map_sim_error)?;
        if seen_hexes.insert(hex_id) {
            hex_ids.push(hex_id);
        }
    }

    apply_hex_transfer_subpass_a(world, &hex_ids, new_owner, &assets, &mut displaced, events)?;
    apply_hex_transfer_subpass_b(world, &displaced, &BTreeSet::new())
}

/// Executes Sub-pass A for `hex_ids` transferring to `new_owner`: collects displaced units and
/// `FieldHq`s, removes non-friendly attachments, resets supply on non-friendly transfers, commits
/// ownership, and emits `DomainEvent::HexCaptured`.
pub(crate) fn apply_hex_transfer_subpass_a(
    world: &mut WorldState,
    hex_ids: &[HexId],
    new_owner: &NationId,
    assets: &PreindexedHexAssets,
    displaced: &mut DisplacedEntities,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    for &hex_id in hex_ids {
        let old_owner = resolve_hex_owner(world, hex_id)?;
        if old_owner.as_ref() == Some(new_owner) {
            continue;
        }
        let coordinate = world
            .static_scenario()
            .hex_coord(hex_id)
            .map_err(map_sim_error)?;

        collect_displaced_ground_unit(world, hex_id, coordinate, new_owner, displaced)?;
        collect_displaced_field_hqs(world, hex_id, coordinate, new_owner, assets, displaced)?;
        remove_non_friendly_attachments(world, hex_id, new_owner, assets)?;

        if !old_owner_shares_friendly_access(world, old_owner.as_ref(), new_owner)? {
            world
                .set_hex_supply_level(hex_id, 0)
                .map_err(map_sim_error)?;
        }

        world
            .set_hex_owner(hex_id, Some(new_owner.clone()))
            .map_err(map_sim_error)?;

        let (has_port, has_airfield) = {
            let static_hex = world
                .static_scenario()
                .static_hex(hex_id)
                .map_err(map_sim_error)?;
            (static_hex.port_level > 0, static_hex.airfield_level > 0)
        };
        events.push(DomainEvent::HexCaptured {
            hex: coordinate,
            old_owner,
            new_owner: new_owner.clone(),
            has_port,
            has_airfield,
        });
    }
    Ok(())
}

/// Executes Sub-pass B once against post-transfer ownership: evacuates displaced ground units
/// in ascending `UnitId` order and `FieldHq`s in ascending `CommandNodeId` order.
pub(crate) fn apply_hex_transfer_subpass_b(
    world: &mut WorldState,
    displaced: &DisplacedEntities,
    excluded_nations: &BTreeSet<NationId>,
) -> Result<(), CampaignError> {
    for (unit_id, &origin_coord) in &displaced.ground_units {
        evacuate_ground_unit(world, unit_id, origin_coord, excluded_nations)?;
    }

    if displaced.field_hqs.is_empty() {
        return Ok(());
    }

    let mut field_hq_counts = count_field_hqs_by_hex(world)?;
    for (node_id, &(origin_hex, origin_coord)) in &displaced.field_hqs {
        evacuate_or_remove_field_hq(
            world,
            node_id,
            origin_hex,
            origin_coord,
            excluded_nations,
            &mut field_hq_counts,
        )?;
    }
    Ok(())
}

/// Returns `true` iff `recipient` is spawned and non-capitulated.
fn is_transfer_recipient_active(world: &WorldState, recipient: &NationId) -> bool {
    match recipient {
        NationId::Major { id } => world
            .diplomacy_weather()
            .major_powers
            .get(id)
            .is_some_and(|power| !power.capitulated),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .is_some_and(|minor| minor.spawned && !minor.capitulated),
    }
}

/// Resolves the current [`NationId`] owning `hex_id` via `world.nation_for_slot`.
pub(crate) fn resolve_hex_owner(
    world: &WorldState,
    hex_id: HexId,
) -> Result<Option<NationId>, CampaignError> {
    let Some(owner_slot) = world.hex_dynamic(hex_id).map_err(map_sim_error)?.owner else {
        return Ok(None);
    };
    let nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
    Ok(Some(nation.clone()))
}

/// Returns `true` iff `old_owner` shares friendly access with `new_owner` (so supply is kept).
fn old_owner_shares_friendly_access(
    world: &WorldState,
    old_owner: Option<&NationId>,
    new_owner: &NationId,
) -> Result<bool, CampaignError> {
    let Some(previous_nation) = old_owner else {
        return Ok(false);
    };
    if previous_nation == new_owner {
        return Ok(true);
    }
    let Some(old_controller) = resolve_active_controller(world, previous_nation) else {
        return Ok(false);
    };
    can_share_friendly_access(world.diplomacy_weather(), &old_controller, new_owner)
        .map_err(map_sim_error)
}

/// Collects a non-friendly ground unit occupying `hex_id` into `displaced.ground_units`.
fn collect_displaced_ground_unit(
    world: &WorldState,
    hex_id: HexId,
    coordinate: HexCoord,
    new_owner: &NationId,
    displaced: &mut DisplacedEntities,
) -> Result<(), CampaignError> {
    let Some(unit_id) = world.ground_unit_at(hex_id).cloned() else {
        return Ok(());
    };
    let unit_owner = match world.entities().ground_units.get(&unit_id) {
        Some(unit) => unit.owner_nation.clone(),
        None => return Ok(()),
    };
    if &unit_owner == new_owner {
        return Ok(());
    }
    let friendly = match resolve_active_controller(world, &unit_owner) {
        Some(controller) => {
            can_share_friendly_access(world.diplomacy_weather(), &controller, new_owner)
                .map_err(map_sim_error)?
        }
        None => false,
    };
    if !friendly {
        displaced.ground_units.entry(unit_id).or_insert(coordinate);
    }
    Ok(())
}

/// Collects all non-friendly co-located `FieldHq` nodes on `hex_id` into `displaced.field_hqs`.
fn collect_displaced_field_hqs(
    world: &WorldState,
    hex_id: HexId,
    coordinate: HexCoord,
    new_owner: &NationId,
    assets: &PreindexedHexAssets,
    displaced: &mut DisplacedEntities,
) -> Result<(), CampaignError> {
    let Some(hq_ids) = assets.field_hqs_by_hex.get(&hex_id) else {
        return Ok(());
    };
    for node_id in hq_ids {
        let Some(node_state) = world.entities().command_nodes.get(node_id) else {
            continue;
        };
        let friendly = can_share_friendly_access(
            world.diplomacy_weather(),
            &node_state.major_power_id,
            new_owner,
        )
        .map_err(map_sim_error)?;
        if !friendly {
            displaced
                .field_hqs
                .entry(node_id.clone())
                .or_insert((hex_id, coordinate));
        }
    }
    Ok(())
}

/// Removes all non-friendly `FixedAttachmentState`s on `hex_id` in ascending `AttachmentId` order.
fn remove_non_friendly_attachments(
    world: &mut WorldState,
    hex_id: HexId,
    new_owner: &NationId,
    assets: &PreindexedHexAssets,
) -> Result<(), CampaignError> {
    let Some(attachment_ids) = assets.attachments_by_hex.get(&hex_id) else {
        return Ok(());
    };
    for attachment_id in attachment_ids {
        let Some(owner_power) = world
            .entities()
            .fixed_attachments
            .get(attachment_id)
            .map(|attachment| attachment.owner_power.clone())
        else {
            continue;
        };
        let friendly =
            can_share_friendly_access(world.diplomacy_weather(), &owner_power, new_owner)
                .map_err(map_sim_error)?;
        if !friendly {
            world
                .remove_fixed_attachment(attachment_id)
                .map_err(map_sim_error)?;
        }
    }
    Ok(())
}

/// Evacuates one displaced ground unit to its nearest legal land hex or destroys it if none exists.
fn evacuate_ground_unit(
    world: &mut WorldState,
    unit_id: &UnitId,
    origin_coord: HexCoord,
    excluded_nations: &BTreeSet<NationId>,
) -> Result<(), CampaignError> {
    let Some((owner_nation, movement_points_remaining, has_acted)) =
        world.entities().ground_units.get(unit_id).map(|unit| {
            (
                unit.owner_nation.clone(),
                unit.movement_points_remaining,
                unit.has_acted,
            )
        })
    else {
        return Ok(());
    };
    let controller = resolve_active_controller(world, &owner_nation);
    let destination = find_nearest_ring_hex(world.static_scenario(), origin_coord, |candidate| {
        is_ground_evacuation_hex_legal(
            world,
            candidate,
            &owner_nation,
            controller.as_ref(),
            excluded_nations,
        )
    })?;

    match destination {
        Some(target_hex) => world
            .move_ground_unit(unit_id, target_hex, movement_points_remaining, has_acted)
            .map_err(map_sim_error),
        None => world.destroy_ground_unit(unit_id).map_err(map_sim_error),
    }
}

/// Checks whether `candidate_hex` is an unoccupied friendly land hex for ground-unit evacuation.
fn is_ground_evacuation_hex_legal(
    world: &WorldState,
    candidate_hex: HexId,
    unit_owner: &NationId,
    unit_controller: Option<&MajorPowerId>,
    excluded_nations: &BTreeSet<NationId>,
) -> Result<bool, CampaignError> {
    let static_hex = world
        .static_scenario()
        .static_hex(candidate_hex)
        .map_err(map_sim_error)?;
    if !static_hex.terrain.is_land() || world.ground_unit_at(candidate_hex).is_some() {
        return Ok(false);
    }
    let Some(hex_owner) = resolve_hex_owner(world, candidate_hex)? else {
        return Ok(false);
    };
    if excluded_nations.contains(&hex_owner) {
        return Ok(false);
    }
    match unit_controller {
        Some(controller) => {
            can_share_friendly_access(world.diplomacy_weather(), controller, &hex_owner)
                .map_err(map_sim_error)
        }
        None => Ok(&hex_owner == unit_owner),
    }
}

/// Counts currently active `FieldHq` nodes per [`HexId`] once before Sub-pass B evacuation.
fn count_field_hqs_by_hex(world: &WorldState) -> Result<BTreeMap<HexId, usize>, CampaignError> {
    let scenario = world.static_scenario();
    let mut counts: BTreeMap<HexId, usize> = BTreeMap::new();
    for node_state in world.entities().command_nodes.values() {
        if let CommandNodeKind::FieldHq { hex } = node_state.kind {
            let hex_id = scenario.hex_id(hex).map_err(map_sim_error)?;
            let entry = counts.entry(hex_id).or_insert(0);
            *entry = entry.saturating_add(1);
        }
    }
    Ok(counts)
}

/// Evacuates one displaced `FieldHq`, or reparents all four subordinate entity classes to its
/// parent `TheaterBranchCommand` and removes the `FieldHq` when zero legal hexes remain.
fn evacuate_or_remove_field_hq(
    world: &mut WorldState,
    node_id: &CommandNodeId,
    origin_hex: HexId,
    origin_coord: HexCoord,
    excluded_nations: &BTreeSet<NationId>,
    field_hq_counts: &mut BTreeMap<HexId, usize>,
) -> Result<(), CampaignError> {
    let Some((major_power_id, parent_theater_id)) = world
        .entities()
        .command_nodes
        .get(node_id)
        .map(|node| (node.major_power_id.clone(), node.parent.clone()))
    else {
        return Ok(());
    };

    let destination =
        find_nearest_prioritized_ring_hex(world.static_scenario(), origin_coord, |candidate| {
            classify_field_hq_destination(
                world,
                candidate,
                origin_hex,
                &major_power_id,
                excluded_nations,
                field_hq_counts,
            )
        })?;

    decrement_field_hq_count(field_hq_counts, origin_hex);
    match destination {
        Some(target_hex) => {
            world
                .move_field_hq(node_id, target_hex)
                .map_err(map_sim_error)?;
            let count = field_hq_counts.entry(target_hex).or_insert(0);
            *count = count.saturating_add(1);
            Ok(())
        }
        None => {
            let parent_id = parent_theater_id.ok_or_else(|| {
                CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "FieldHq is missing parent TheaterBranchCommand",
                )
            })?;
            reparent_all_field_hq_subordinates(world, node_id, &parent_id)?;
            world.remove_field_hq(node_id).map_err(map_sim_error)
        }
    }
}

/// Decrements the tracked active `FieldHq` count on `hex_id`, removing zero entries.
fn decrement_field_hq_count(field_hq_counts: &mut BTreeMap<HexId, usize>, hex_id: HexId) {
    if let Some(count) = field_hq_counts.get_mut(&hex_id) {
        if *count <= 1 {
            field_hq_counts.remove(&hex_id);
        } else {
            *count -= 1;
        }
    }
}

/// Classifies `candidate_hex` for `FieldHq` evacuation as `Some(has_field_hq)` when legal or `None`.
fn classify_field_hq_destination(
    world: &WorldState,
    candidate_hex: HexId,
    origin_hex: HexId,
    hq_power: &MajorPowerId,
    excluded_nations: &BTreeSet<NationId>,
    field_hq_counts: &BTreeMap<HexId, usize>,
) -> Result<Option<bool>, CampaignError> {
    if candidate_hex == origin_hex {
        return Ok(None);
    }
    let static_hex = world
        .static_scenario()
        .static_hex(candidate_hex)
        .map_err(map_sim_error)?;
    if !static_hex.terrain.is_land() {
        return Ok(None);
    }
    let Some(hex_owner) = resolve_hex_owner(world, candidate_hex)? else {
        return Ok(None);
    };
    if excluded_nations.contains(&hex_owner) {
        return Ok(None);
    }
    if !can_share_friendly_access(world.diplomacy_weather(), hq_power, &hex_owner)
        .map_err(map_sim_error)?
    {
        return Ok(None);
    }
    if let Some(occupant_unit_id) = world.ground_unit_at(candidate_hex)
        && let Some(occupant_unit) = world.entities().ground_units.get(occupant_unit_id)
    {
        if excluded_nations.contains(&occupant_unit.owner_nation) {
            return Ok(None);
        }
        if !can_share_friendly_access(
            world.diplomacy_weather(),
            hq_power,
            &occupant_unit.owner_nation,
        )
        .map_err(map_sim_error)?
        {
            return Ok(None);
        }
    }
    let has_field_hq = field_hq_counts.get(&candidate_hex).copied().unwrap_or(0) > 0;
    Ok(Some(has_field_hq))
}

/// Reassigns all ground units, port ships, task forces, and air wings attached to `field_hq_id`
/// onto `parent_theater_id` in deterministic ascending entity-ID order before `remove_field_hq`.
fn reparent_all_field_hq_subordinates(
    world: &mut WorldState,
    field_hq_id: &CommandNodeId,
    parent_theater_id: &CommandNodeId,
) -> Result<(), CampaignError> {
    let ground_unit_ids: Vec<UnitId> = world
        .entities()
        .ground_units
        .iter()
        .filter(|(_, unit)| &unit.command_node_id == field_hq_id)
        .map(|(unit_id, _)| unit_id.clone())
        .collect();
    let port_ship_ids: Vec<sim_core::ShipId> = world
        .entities()
        .port_ships
        .iter()
        .filter(|(_, ship)| &ship.command_node_id == field_hq_id)
        .map(|(ship_id, _)| ship_id.clone())
        .collect();
    let task_force_ids: Vec<sim_core::TaskForceId> = world
        .entities()
        .task_forces
        .iter()
        .filter(|(_, task_force)| &task_force.command_node_id == field_hq_id)
        .map(|(task_force_id, _)| task_force_id.clone())
        .collect();
    let air_wing_ids: Vec<sim_core::AirWingId> = world
        .entities()
        .air_wings
        .iter()
        .filter(|(_, wing)| &wing.command_node_id == field_hq_id)
        .map(|(wing_id, _)| wing_id.clone())
        .collect();

    for id in ground_unit_ids {
        world
            .reassign_command(
                CommandableEntityRef::GroundUnit { id },
                parent_theater_id.clone(),
            )
            .map_err(map_sim_error)?;
    }
    for id in port_ship_ids {
        world
            .reassign_command(
                CommandableEntityRef::PortShip { id },
                parent_theater_id.clone(),
            )
            .map_err(map_sim_error)?;
    }
    for id in task_force_ids {
        world
            .reassign_command(
                CommandableEntityRef::TaskForce { id },
                parent_theater_id.clone(),
            )
            .map_err(map_sim_error)?;
    }
    for id in air_wing_ids {
        world
            .reassign_command(
                CommandableEntityRef::AirWing { id },
                parent_theater_id.clone(),
            )
            .map_err(map_sim_error)?;
    }
    Ok(())
}
