//! Shared land hex capture, supply reset, capture infrastructure damage, non-friendly fixed
//! attachment removal, and two-sub-pass overrun `FieldHq` evacuation / 4-class subordinate
//! reparenting (`G-4`, `G-5`, `INV-3`, `INV-4`, `RSK-011`, `RSK-048`).

use std::collections::BTreeMap;

use fog_of_war::{AnnotatedDomainEvent, EventAttribution};
use sim_core::{
    AttachmentId, CommandNodeId, CommandNodeKind, CommandableEntityRef, DomainEvent,
    FixedAttachmentState, HexCoord, HexDynamicState, HexId, MajorPowerId, NationId, StaticHex,
    WorldState, hex_distance,
};

use crate::diplomacy::resolve_active_controller;
use crate::error::{GroundError, GroundErrorCode, map_sim_error};
use crate::types::HexCaptureOutcome;
use crate::{CAPTURE_INFRA_DAMAGE_DELTA, MAX_INFRA_DAMAGE};

/// Returns `true` iff a land hex carries any infrastructure eligible for capture damage.
fn hex_has_infrastructure(static_hex: &StaticHex, dynamic_hex: &HexDynamicState) -> bool {
    static_hex.rail
        || static_hex.road
        || static_hex.port_level > 0
        || static_hex.airfield_level > 0
        || static_hex.depot_level > 0
        || dynamic_hex.civilian_factories > 0
        || dynamic_hex.military_factories > 0
        || dynamic_hex.mine_developed
}

/// Output of Sub-pass A capture on a single land hex before Sub-pass B `FieldHq` evacuation.
pub(crate) struct CaptureSubpassAResult {
    pub(crate) captured: bool,
    pub(crate) infra_damage_delta: u16,
    pub(crate) removed_attachments: Vec<FixedAttachmentState>,
    pub(crate) events: Vec<AnnotatedDomainEvent>,
}

/// Removes non-friendly `FixedAttachmentState`s on `hex` in ascending `AttachmentId` order.
fn remove_non_friendly_attachments(
    world: &mut WorldState,
    hex: HexId,
    capturing_controller: &MajorPowerId,
) -> Result<Vec<FixedAttachmentState>, GroundError> {
    let mut attachment_ids_to_remove: Vec<AttachmentId> = Vec::new();
    for (attachment_id, attachment) in &world.entities().fixed_attachments {
        if attachment.hex != hex {
            continue;
        }
        let attachment_nation = NationId::Major {
            id: attachment.owner_power.clone(),
        };
        if !world
            .can_share_friendly_access(capturing_controller, &attachment_nation)
            .map_err(map_sim_error)?
        {
            attachment_ids_to_remove.push(attachment_id.clone());
        }
    }

    let mut removed_attachments = Vec::with_capacity(attachment_ids_to_remove.len());
    for attachment_id in attachment_ids_to_remove {
        let removed = world
            .remove_fixed_attachment(&attachment_id)
            .map_err(map_sim_error)?;
        removed_attachments.push(removed);
    }
    Ok(removed_attachments)
}

/// Records all non-friendly on-map `FieldHq` nodes standing on `hex_coordinate` into
/// `overrun_field_hqs`, preserving their original overrun coordinates.
fn collect_overrun_field_hqs(
    world: &WorldState,
    hex_coordinate: HexCoord,
    capturing_controller: &MajorPowerId,
    overrun_field_hqs: &mut BTreeMap<CommandNodeId, HexCoord>,
) -> Result<(), GroundError> {
    for (node_id, command_node) in &world.entities().command_nodes {
        let CommandNodeKind::FieldHq { hex: hq_coordinate } = command_node.kind else {
            continue;
        };
        if hq_coordinate != hex_coordinate {
            continue;
        }
        let hq_nation = NationId::Major {
            id: command_node.major_power_id.clone(),
        };
        if !world
            .can_share_friendly_access(capturing_controller, &hq_nation)
            .map_err(map_sim_error)?
        {
            overrun_field_hqs
                .entry(node_id.clone())
                .or_insert(hq_coordinate);
        }
    }
    Ok(())
}

/// Applies Sub-pass A capture on a single already-validated land `hex`: ownership transfer,
/// supply reset to `0`, capture infrastructure damage, public `HexCaptured` event emission,
/// ascending non-friendly `FixedAttachmentState` removal, and overrun `FieldHq` collection.
pub(crate) fn apply_capture_subpass_a(
    world: &mut WorldState,
    hex: HexId,
    capturing_nation: &NationId,
    capturing_controller: &MajorPowerId,
    overrun_field_hqs: &mut BTreeMap<CommandNodeId, HexCoord>,
) -> Result<CaptureSubpassAResult, GroundError> {
    let dynamic_hex = *world.hex_dynamic(hex).map_err(map_sim_error)?;
    let old_owner = match dynamic_hex.owner {
        Some(owner_slot) => Some(
            world
                .nation_for_slot(owner_slot)
                .map_err(map_sim_error)?
                .clone(),
        ),
        None => None,
    };

    if let Some(ref existing_owner) = old_owner
        && world
            .can_share_friendly_access(capturing_controller, existing_owner)
            .map_err(map_sim_error)?
    {
        return Ok(CaptureSubpassAResult {
            captured: false,
            infra_damage_delta: 0,
            removed_attachments: Vec::new(),
            events: Vec::new(),
        });
    }

    let static_hex = *world
        .static_scenario()
        .static_hex(hex)
        .map_err(map_sim_error)?;
    let hex_coordinate = world.hex_coord(hex).map_err(map_sim_error)?;

    world
        .set_hex_owner(hex, Some(capturing_nation.clone()))
        .map_err(map_sim_error)?;
    world.set_hex_supply_level(hex, 0).map_err(map_sim_error)?;

    let infra_damage_delta = if old_owner.is_some()
        && hex_has_infrastructure(&static_hex, &dynamic_hex)
        && dynamic_hex.infra_damage < MAX_INFRA_DAMAGE
    {
        let updated_damage = dynamic_hex
            .infra_damage
            .saturating_add(CAPTURE_INFRA_DAMAGE_DELTA)
            .min(MAX_INFRA_DAMAGE);
        let applied_delta = updated_damage.saturating_sub(dynamic_hex.infra_damage);
        world
            .set_hex_infra_damage(hex, updated_damage)
            .map_err(map_sim_error)?;
        applied_delta
    } else {
        0
    };

    let capture_event = AnnotatedDomainEvent {
        event: DomainEvent::HexCaptured {
            hex: hex_coordinate,
            old_owner,
            new_owner: capturing_nation.clone(),
            has_port: static_hex.port_level > 0,
            has_airfield: static_hex.airfield_level > 0,
        },
        attribution: EventAttribution {
            former_facility_owner_side: None,
            moving_entity_side: None,
            contacted_entity_side: None,
        },
    };

    let removed_attachments = remove_non_friendly_attachments(world, hex, capturing_controller)?;
    collect_overrun_field_hqs(
        world,
        hex_coordinate,
        capturing_controller,
        overrun_field_hqs,
    )?;

    Ok(CaptureSubpassAResult {
        captured: true,
        infra_damage_delta,
        removed_attachments,
        events: vec![capture_event],
    })
}

/// Total-order ranking key for overrun `FieldHq` evacuation destinations (`§2.3.5 #4`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct EvacuationCandidate {
    /// `false` (outside hostile ZOC) beats `true` (inside hostile ZOC).
    in_hostile_zoc: bool,
    /// `false` (unoccupied) beats `true` (occupied by a friendly ground unit).
    is_occupied_by_ground_unit: bool,
    /// Hex distance from the `FieldHq`'s original overrun hex.
    distance: u32,
    /// Deterministic lowest `HexId` tie-breaker.
    hex_id: HexId,
}

/// Selects the optimal evacuation destination for an overrun `FieldHq` owned by `hq_power` from
/// `original_hq_coordinate`, minimizing `(in_hostile_zoc, is_occupied_by_ground_unit,
/// hex_distance, hex_id)` via strict `<` while excluding hexes occupied by non-friendly ground
/// units.
fn find_best_field_hq_evacuation_hex(
    world: &WorldState,
    hq_power: &MajorPowerId,
    original_hq_coordinate: HexCoord,
) -> Result<Option<HexId>, GroundError> {
    let scenario = world.static_scenario();
    let mut best_candidate: Option<EvacuationCandidate> = None;

    for (hex_index, dynamic_hex) in world.hexes().iter().enumerate() {
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let candidate_hex = HexId(u32::try_from(hex_index).map_err(|_| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "hex arena index exceeded u32 ceiling",
            )
        })?);
        if !scenario
            .static_hex(candidate_hex)
            .map_err(map_sim_error)?
            .terrain
            .is_land()
        {
            continue;
        }
        let owner_nation = scenario
            .nation_for_slot(owner_slot)
            .map_err(map_sim_error)?;
        if !world
            .can_share_friendly_access(hq_power, owner_nation)
            .map_err(map_sim_error)?
        {
            continue;
        }

        let is_occupied_by_ground_unit =
            if let Some(occupant_id) = world.ground_unit_at(candidate_hex) {
                let Some(occupant) = world.entities().ground_units.get(occupant_id) else {
                    continue;
                };
                if !world
                    .can_share_friendly_access(hq_power, &occupant.owner_nation)
                    .map_err(map_sim_error)?
                {
                    continue;
                }
                true
            } else {
                false
            };

        let in_hostile_zoc = world
            .is_in_enemy_zoc(candidate_hex, hq_power)
            .map_err(map_sim_error)?;
        let candidate_coordinate = scenario.hex_coord(candidate_hex).map_err(map_sim_error)?;
        let candidate = EvacuationCandidate {
            in_hostile_zoc,
            is_occupied_by_ground_unit,
            distance: hex_distance(original_hq_coordinate, candidate_coordinate),
            hex_id: candidate_hex,
        };

        if best_candidate.is_none_or(|best| candidate < best) {
            best_candidate = Some(candidate);
        }
    }

    Ok(best_candidate.map(|candidate| candidate.hex_id))
}

/// Reparents all direct subordinates of `hq_node_id` across all four `CommandableEntityRef`
/// classes onto `parent_node_id` in canonical ascending entity order before removing `hq_node_id`.
fn reparent_and_remove_field_hq(
    world: &mut WorldState,
    hq_node_id: &CommandNodeId,
    parent_node_id: &CommandNodeId,
) -> Result<(), GroundError> {
    let mut subordinates: Vec<CommandableEntityRef> = Vec::new();
    for (unit_id, unit) in &world.entities().ground_units {
        if &unit.command_node_id == hq_node_id {
            subordinates.push(CommandableEntityRef::GroundUnit {
                id: unit_id.clone(),
            });
        }
    }
    for (ship_id, ship) in &world.entities().port_ships {
        if &ship.command_node_id == hq_node_id {
            subordinates.push(CommandableEntityRef::PortShip {
                id: ship_id.clone(),
            });
        }
    }
    for (task_force_id, task_force) in &world.entities().task_forces {
        if &task_force.command_node_id == hq_node_id {
            subordinates.push(CommandableEntityRef::TaskForce {
                id: task_force_id.clone(),
            });
        }
    }
    for (air_wing_id, air_wing) in &world.entities().air_wings {
        if &air_wing.command_node_id == hq_node_id {
            subordinates.push(CommandableEntityRef::AirWing {
                id: air_wing_id.clone(),
            });
        }
    }

    for subordinate in subordinates {
        world
            .reassign_command(subordinate, parent_node_id.clone())
            .map_err(map_sim_error)?;
    }
    world.remove_field_hq(hq_node_id).map_err(map_sim_error)
}

/// Sub-pass B: evacuates or reparents-and-removes every collected overrun `FieldHq` strictly once
/// in ascending `CommandNodeId` order from its original overrun coordinate.
pub(crate) fn reconcile_overrun_field_hqs(
    world: &mut WorldState,
    overrun_field_hqs: &BTreeMap<CommandNodeId, HexCoord>,
) -> Result<(), GroundError> {
    for (hq_node_id, &original_coordinate) in overrun_field_hqs {
        let Some(command_node) = world.entities().command_nodes.get(hq_node_id) else {
            continue;
        };
        let hq_power = command_node.major_power_id.clone();
        let parent_node_id = command_node.parent.clone().ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::SimCoreError,
                "overrun FieldHq is missing parent TheaterBranchCommand",
            )
        })?;

        if let Some(evacuation_hex) =
            find_best_field_hq_evacuation_hex(world, &hq_power, original_coordinate)?
        {
            world
                .move_field_hq(hq_node_id, evacuation_hex)
                .map_err(map_sim_error)?;
        } else {
            reparent_and_remove_field_hq(world, hq_node_id, &parent_node_id)?;
        }
    }
    Ok(())
}

/// Captures a land hex for `capturing_nation`, resetting supply to `0`, applying capture
/// infrastructure damage when applicable, removing non-friendly fixed attachments, and evacuating
/// or reparenting overrun opposing `FieldHq`s.
///
/// # Errors
///
/// Returns [`GroundErrorCode::PreconditionFailed`] or [`GroundErrorCode::SimCoreError`] with zero
/// `WorldState` mutation when victory is already declared, `hex` is out of bounds or sea, or
/// `capturing_nation` lacks an active non-capitulated controlling major power.
pub fn capture_land_hex(
    world: &mut WorldState,
    hex: HexId,
    capturing_nation: &NationId,
) -> Result<HexCaptureOutcome, GroundError> {
    if world.turn_meta().victor.is_some() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "cannot capture a land hex after campaign victory",
        ));
    }
    let static_hex = world
        .static_scenario()
        .static_hex(hex)
        .map_err(map_sim_error)?;
    if !static_hex.terrain.is_land() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "capture_land_hex requires a land hex",
        ));
    }
    let capturing_controller = resolve_active_controller(world, capturing_nation)?;

    let mut overrun_field_hqs = BTreeMap::new();
    let subpass_a = apply_capture_subpass_a(
        world,
        hex,
        capturing_nation,
        &capturing_controller,
        &mut overrun_field_hqs,
    )?;
    if !subpass_a.captured {
        return Ok(HexCaptureOutcome::default());
    }
    reconcile_overrun_field_hqs(world, &overrun_field_hqs)?;

    Ok(HexCaptureOutcome {
        captured: true,
        infra_damage_delta: subpass_a.infra_damage_delta,
        removed_attachments: subpass_a.removed_attachments,
        events: subpass_a.events,
    })
}
