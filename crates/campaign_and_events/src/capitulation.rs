//! Two-phase simultaneous-collapse nation capitulation evaluation, controlling-major cascade,
//! dynamic entity/ship/attachment/`FieldHq` disbandment, and three-sweep batch territory cleanup
//! (`G-5`, `INV-2`, `INV-4`, `REV-062`).

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    AirWingId, AttachmentId, CommandNodeId, CommandNodeKind, DiplomaticStatusView, DomainEvent,
    EventId, HexCoord, HexId, MajorPowerId, MinorNationId, NationId, PlayableSide, ShipId, SideId,
    TaskForceId, UnitId, WorldState,
};

use crate::diplomacy::{
    compute_major_power_controlled_vps, opposing_side, resolve_playable_side,
    select_minor_target_command_node, select_surviving_allied_controller,
};
use crate::error::{CampaignError, CampaignErrorCode, map_sim_error};
use crate::hex_transfer::{
    DisplacedEntities, PreindexedHexAssets, apply_hex_transfer_subpass_a,
    apply_hex_transfer_subpass_b, resolve_hex_owner,
};
use crate::types::CapitulationReport;

/// Pre-pass immutable capitulation plan produced by Phase 1 for one atomic batch.
struct CapitulationBatchEntry {
    /// Nation capitulating in this batch.
    nation: NationId,
    /// Playable side credited with forcing capitulation.
    victor_side: PlayableSide,
    /// Surviving major power receiving remaining owned hexes, or `None` to skip transfer.
    conqueror_power: Option<MajorPowerId>,
}

/// Complete pre-pass plan separating nations capitulating in this batch from surviving minors
/// transferring to a surviving allied major power when their controller capitulates.
struct CapitulationPlan {
    /// Nations capitulating in canonical `[Minor, Major]` order.
    batch: Vec<CapitulationBatchEntry>,
    /// Surviving non-capitulating minors re-homed to a surviving allied major power.
    minor_transfers: Vec<(MinorNationId, MajorPowerId)>,
}

/// Partition of active minors into those capitulating in this batch and those transferring to a
/// surviving allied major power.
struct MinorPartition {
    /// Minors that meet direct eligibility or cascade because no matching allied major survives.
    eligible_minors: BTreeMap<MinorNationId, PlayableSide>,
    /// Surviving minors to re-home to a surviving allied major power before HQ removal.
    minor_transfers: Vec<(MinorNationId, MajorPowerId)>,
}

/// Runs the two-phase simultaneous-collapse nation capitulation snapshot, surviving-minor control
/// transfer (or cascade when zero matching allied majors survive), entity/attachment/`FieldHq`
/// disbandment, and three-sweep territory cleanup (`PHASE_CAPITULATION_CHECK`).
///
/// # After This Call
///
/// In the same closure (before calling [`crate::evaluate_victory`]), reconcile every emitted
/// `DomainEvent::HexCaptured` port/airfield using the hex's live post-pass owner, prune
/// capitulated production queues for every emitted `DomainEvent::NationCapitulated`, and
/// recompute supply.
///
/// # Errors
///
/// Returns [`CampaignErrorCode::MatchEnded`] if a victor is already declared or
/// [`CampaignErrorCode::SimCoreError`] if an underlying `sim_core` query or mutator fails.
pub fn evaluate_capitulations(world: &mut WorldState) -> Result<CapitulationReport, CampaignError> {
    if world.turn_meta().victor.is_some() {
        return Err(CampaignError::new(
            CampaignErrorCode::MatchEnded,
            "capitulations cannot be evaluated after a victor is declared",
        ));
    }

    let plan = build_capitulation_plan(world)?;
    if plan.batch.is_empty() {
        return Ok(CapitulationReport {
            capitulated_nations: Vec::new(),
            events: Vec::new(),
        });
    }

    let batch_nation_set: BTreeSet<NationId> = plan
        .batch
        .iter()
        .map(|entry| entry.nation.clone())
        .collect();

    // Phase 2a-i: Disband mobile/based forces of every capitulating nation before transfers or HQ removal.
    for entry in &plan.batch {
        disband_capitulating_nation_forces(world, &entry.nation)?;
    }

    let mut events = Vec::new();

    // Phase 2a-ii: Transfer surviving minors of capitulating majors to surviving allied controllers
    // before removing the capitulating majors' Field HQs.
    for (minor_id, new_controller) in &plan.minor_transfers {
        let target_node = select_minor_target_command_node(world, new_controller)?;
        let bound_node_id = world
            .transfer_minor_control(minor_id, new_controller, target_node)
            .map_err(map_sim_error)?;
        events.push(DomainEvent::MinorAligned {
            minor_nation_id: minor_id.clone(),
            controlling_major_power: new_controller.clone(),
            command_node_id: bound_node_id,
        });
    }

    // Phase 2a-iii: Remove fixed attachments, now-empty Field HQs, and pending decisions of capitulating majors.
    for entry in &plan.batch {
        if let NationId::Major { id: major_power } = &entry.nation {
            disband_major_power_structures_and_decisions(world, major_power)?;
        }
    }

    let mut displaced = DisplacedEntities::default();
    let assets = PreindexedHexAssets::build(world)?;

    // Phase 2b-i: Single O(H) pre-bucket scan followed by batch-wide Sub-pass A hex transfers.
    let conquered_nations: BTreeSet<NationId> = plan
        .batch
        .iter()
        .filter(|entry| entry.conqueror_power.is_some())
        .map(|entry| entry.nation.clone())
        .collect();
    let owned_hexes_by_nation = bucket_owned_land_hexes_for_batch(world, &conquered_nations)?;

    for entry in &plan.batch {
        if let Some(conqueror_power) = &entry.conqueror_power
            && let Some(owned_hexes) = owned_hexes_by_nation.get(&entry.nation)
        {
            let conqueror_nation = NationId::Major {
                id: conqueror_power.clone(),
            };
            apply_hex_transfer_subpass_a(
                world,
                owned_hexes,
                &conqueror_nation,
                &assets,
                &mut displaced,
                &mut events,
            )?;
        }
    }

    // Phase 2b-ii: Global Sub-pass B evacuation against the finalized territory map.
    apply_hex_transfer_subpass_b(world, &displaced, &batch_nation_set)?;

    // Phase 2b-iii: Commit capitulation flags and emit NationCapitulated in canonical order.
    let mut capitulated_nations = Vec::with_capacity(plan.batch.len());
    for entry in plan.batch {
        world
            .capitulate_nation(&entry.nation)
            .map_err(map_sim_error)?;
        capitulated_nations.push(entry.nation.clone());
        events.push(DomainEvent::NationCapitulated {
            nation: entry.nation,
            victor_side: entry.victor_side,
        });
    }

    Ok(CapitulationReport {
        capitulated_nations,
        events,
    })
}

/// Phase 1: Evaluates eligibility against the pre-pass snapshot, partitions surviving minors under
/// capitulating majors into allied transfers vs. last-major cascades, resolves conqueror powers
/// strictly from surviving majors, and orders `[Minor, Major]`.
fn build_capitulation_plan(world: &WorldState) -> Result<CapitulationPlan, CampaignError> {
    let eligible_majors = collect_eligible_majors(world)?;
    let surviving_majors: BTreeSet<MajorPowerId> = world
        .diplomacy_weather()
        .major_powers
        .iter()
        .filter(|(major_id, state)| !state.capitulated && !eligible_majors.contains_key(*major_id))
        .map(|(major_id, _)| major_id.clone())
        .collect();
    let power_vps = compute_major_power_controlled_vps(world)?;
    let minor_partition = collect_eligible_minors_and_transfers(
        world,
        &eligible_majors,
        &surviving_majors,
        &power_vps,
    )?;

    let mut batch =
        Vec::with_capacity(minor_partition.eligible_minors.len() + eligible_majors.len());
    for (minor_id, victor_side) in minor_partition.eligible_minors {
        batch.push(build_batch_entry(
            world,
            NationId::Minor { id: minor_id },
            victor_side,
            &surviving_majors,
        )?);
    }
    for (major_id, victor_side) in eligible_majors {
        batch.push(build_batch_entry(
            world,
            NationId::Major { id: major_id },
            victor_side,
            &surviving_majors,
        )?);
    }
    Ok(CapitulationPlan {
        batch,
        minor_transfers: minor_partition.minor_transfers,
    })
}

/// Collects all active major powers meeting direct capitulation eligibility against the snapshot.
fn collect_eligible_majors(
    world: &WorldState,
) -> Result<BTreeMap<MajorPowerId, PlayableSide>, CampaignError> {
    let scenario = world.static_scenario();
    let mut eligible_majors = BTreeMap::new();
    for (major_id, major_state) in &world.diplomacy_weather().major_powers {
        if major_state.capitulated {
            continue;
        }
        let Some(major_def) = scenario.major_power_defs().get(major_id) else {
            continue;
        };
        if let Some(victor_side) = evaluate_single_nation_eligibility(
            world,
            major_def.capital_hex,
            &major_state.side_id,
            major_state.belligerent,
            major_state.morale_bps,
            major_def.capitulation_threshold_bps,
        )? {
            eligible_majors.insert(major_id.clone(), victor_side);
        }
    }
    Ok(eligible_majors)
}

/// Collects all active minor nations meeting direct eligibility, re-homes surviving minors of
/// capitulating majors to the best surviving allied major matching belligerency, and cascades a
/// minor only when zero matching surviving allied majors remain.
fn collect_eligible_minors_and_transfers(
    world: &WorldState,
    eligible_majors: &BTreeMap<MajorPowerId, PlayableSide>,
    surviving_majors: &BTreeSet<MajorPowerId>,
    power_vps: &BTreeMap<MajorPowerId, i64>,
) -> Result<MinorPartition, CampaignError> {
    let scenario = world.static_scenario();
    let diplomacy = world.diplomacy_weather();
    let mut eligible_minors = BTreeMap::new();

    for (minor_id, minor_state) in &diplomacy.minor_nations {
        if !minor_state.spawned || minor_state.capitulated {
            continue;
        }
        let Some(minor_def) = scenario.minor_nation_defs().get(minor_id) else {
            continue;
        };
        if let Some(victor_side) = evaluate_single_nation_eligibility(
            world,
            minor_def.capital_hex,
            &minor_state.side_id,
            minor_state.belligerent,
            minor_state.morale_bps,
            minor_def.capitulation_threshold_bps,
        )? {
            eligible_minors.insert(minor_id.clone(), victor_side);
        }
    }

    let mut minor_transfers = Vec::new();
    for (minor_id, minor_state) in &diplomacy.minor_nations {
        if !minor_state.spawned || minor_state.capitulated || eligible_minors.contains_key(minor_id)
        {
            continue;
        }
        let Some(controller_id) = &minor_state.controlling_major_power else {
            continue;
        };
        let Some(&controller_victor_side) = eligible_majors.get(controller_id) else {
            continue;
        };
        let Some(minor_def) = scenario.minor_nation_defs().get(minor_id) else {
            continue;
        };
        if let Some(new_controller) = select_surviving_allied_controller(
            world,
            &minor_state.side_id,
            minor_state.belligerent,
            minor_def.capital_hex,
            surviving_majors,
            power_vps,
        ) {
            minor_transfers.push((minor_id.clone(), new_controller));
        } else {
            eligible_minors.insert(minor_id.clone(), controller_victor_side);
        }
    }
    Ok(MinorPartition {
        eligible_minors,
        minor_transfers,
    })
}

/// Constructs one [`CapitulationBatchEntry`] by resolving `nation`'s capital, side, and conqueror.
fn build_batch_entry(
    world: &WorldState,
    nation: NationId,
    victor_side: PlayableSide,
    surviving_majors: &BTreeSet<MajorPowerId>,
) -> Result<CapitulationBatchEntry, CampaignError> {
    let scenario = world.static_scenario();
    let diplomacy = world.diplomacy_weather();
    let (capital_coord, side_id) = match &nation {
        NationId::Minor { id } => {
            let capital_coord = scenario
                .minor_nation_defs()
                .get(id)
                .map(|definition| definition.capital_hex)
                .ok_or_else(|| {
                    CampaignError::new(
                        CampaignErrorCode::PreconditionFailed,
                        "minor nation definition missing during capitulation",
                    )
                })?;
            let side_id = diplomacy
                .minor_nations
                .get(id)
                .map(|state| state.side_id.clone())
                .ok_or_else(|| {
                    CampaignError::new(
                        CampaignErrorCode::PreconditionFailed,
                        "minor nation state missing during capitulation",
                    )
                })?;
            (capital_coord, side_id)
        }
        NationId::Major { id } => {
            let capital_coord = scenario
                .major_power_defs()
                .get(id)
                .map(|definition| definition.capital_hex)
                .ok_or_else(|| {
                    CampaignError::new(
                        CampaignErrorCode::PreconditionFailed,
                        "major power definition missing during capitulation",
                    )
                })?;
            let side_id = diplomacy
                .major_powers
                .get(id)
                .map(|state| state.side_id.clone())
                .ok_or_else(|| {
                    CampaignError::new(
                        CampaignErrorCode::PreconditionFailed,
                        "major power state missing during capitulation",
                    )
                })?;
            (capital_coord, side_id)
        }
    };

    let conqueror_power = select_conqueror_power(
        world,
        capital_coord,
        &side_id,
        victor_side,
        surviving_majors,
    )?;
    Ok(CapitulationBatchEntry {
        nation,
        victor_side,
        conqueror_power,
    })
}

/// Evaluates Rule (a) capital occupation + morale threshold and Rule (b) belligerent zero-morale
/// collapse for one active nation against the pre-pass snapshot.
fn evaluate_single_nation_eligibility(
    world: &WorldState,
    capital_coord: HexCoord,
    nation_side_id: &SideId,
    belligerent: bool,
    morale_bps: u16,
    capitulation_threshold_bps: u16,
) -> Result<Option<PlayableSide>, CampaignError> {
    let scenario = world.static_scenario();
    if morale_bps <= capitulation_threshold_bps {
        let capital_hex = scenario.hex_id(capital_coord).map_err(map_sim_error)?;
        if let Some(occupier) = resolve_hex_owner(world, capital_hex)?
            && let Some(occupier_status) = world
                .diplomacy_weather()
                .nation_diplomatic_status(&occupier)
            && occupier_status.spawned
            && !occupier_status.capitulated
            && &occupier_status.side_id != nation_side_id
            && let Some(occupier_playable_side) =
                resolve_playable_side(scenario, &occupier_status.side_id)
        {
            return Ok(Some(occupier_playable_side));
        }
    }

    if belligerent
        && morale_bps == 0
        && let Some(nation_playable_side) = resolve_playable_side(scenario, nation_side_id)
    {
        return Ok(Some(opposing_side(nation_playable_side)));
    }

    Ok(None)
}

/// Selects `conqueror_power` strictly from `surviving_majors` via Rules (i)–(iv).
fn select_conqueror_power(
    world: &WorldState,
    capital_coord: HexCoord,
    nation_side_id: &SideId,
    victor_side: PlayableSide,
    surviving_majors: &BTreeSet<MajorPowerId>,
) -> Result<Option<MajorPowerId>, CampaignError> {
    let scenario = world.static_scenario();
    let diplomacy = world.diplomacy_weather();

    // (i) Controlling major power of capital's pre-pass occupier if surviving and on victor_side.
    let capital_hex = scenario.hex_id(capital_coord).map_err(map_sim_error)?;
    if let Some(occupier) = resolve_hex_owner(world, capital_hex)?
        && let Some(occupier_controller) = world
            .controlling_major_power(&occupier)
            .map_err(map_sim_error)?
        && surviving_majors.contains(&occupier_controller)
        && diplomacy
            .major_powers
            .get(&occupier_controller)
            .is_some_and(|power| {
                resolve_playable_side(scenario, &power.side_id) == Some(victor_side)
            })
    {
        return Ok(Some(occupier_controller));
    }

    // (ii) Lowest surviving opposing major on victor_side, preferring belligerent powers first.
    if let Some(opposing_major) = surviving_majors
        .iter()
        .filter_map(|major_id| {
            let power = diplomacy.major_powers.get(major_id)?;
            (resolve_playable_side(scenario, &power.side_id) == Some(victor_side))
                .then_some((u8::from(!power.belligerent), major_id))
        })
        .min_by_key(|&(priority, major_id)| (priority, major_id))
        .map(|(_, major_id)| major_id.clone())
    {
        return Ok(Some(opposing_major));
    }

    // (iii) Lowest surviving allied major on the capitulating nation's own side (neutral minors match none).
    if let Some(allied_major) = surviving_majors.iter().find(|major_id| {
        diplomacy
            .major_powers
            .get(*major_id)
            .is_some_and(|power| &power.side_id == nation_side_id)
    }) {
        return Ok(Some(allied_major.clone()));
    }

    // (iv) No eligible surviving major exists (skip territory transfer).
    Ok(None)
}

/// Phase 2a-i: Dynamically queries and removes all ground units, task forces, surviving task-force
/// ships (`REV-062`), port ships, and air wings belonging to `nation`.
fn disband_capitulating_nation_forces(
    world: &mut WorldState,
    nation: &NationId,
) -> Result<(), CampaignError> {
    let ground_unit_ids: Vec<UnitId> = world
        .entities()
        .ground_units
        .iter()
        .filter(|(_, unit)| &unit.owner_nation == nation)
        .map(|(unit_id, _)| unit_id.clone())
        .collect();
    for unit_id in ground_unit_ids {
        world.destroy_ground_unit(&unit_id).map_err(map_sim_error)?;
    }

    let owned_task_force_ids: Vec<TaskForceId> = world
        .entities()
        .task_forces
        .iter()
        .filter(|(_, task_force)| &task_force.owner_nation == nation)
        .map(|(task_force_id, _)| task_force_id.clone())
        .collect();
    for task_force_id in owned_task_force_ids {
        world
            .destroy_task_force(&task_force_id)
            .map_err(map_sim_error)?;
    }

    let surviving_task_force_sinks: Vec<(TaskForceId, BTreeSet<ShipId>)> = world
        .entities()
        .task_forces
        .iter()
        .filter_map(|(task_force_id, task_force)| {
            let ship_ids: BTreeSet<ShipId> = task_force
                .ships
                .iter()
                .filter(|(_, ship)| &ship.owner_nation == nation)
                .map(|(ship_id, _)| ship_id.clone())
                .collect();
            (!ship_ids.is_empty()).then_some((task_force_id.clone(), ship_ids))
        })
        .collect();
    for (task_force_id, sunk_ship_ids) in surviving_task_force_sinks {
        world
            .sink_ships_in_task_force(&task_force_id, &sunk_ship_ids)
            .map_err(map_sim_error)?;
    }

    let port_ship_ids: Vec<ShipId> = world
        .entities()
        .port_ships
        .iter()
        .filter(|(_, ship)| &ship.owner_nation == nation)
        .map(|(ship_id, _)| ship_id.clone())
        .collect();
    for ship_id in port_ship_ids {
        world.remove_port_ship(&ship_id).map_err(map_sim_error)?;
    }

    let air_wing_ids: Vec<AirWingId> = world
        .entities()
        .air_wings
        .iter()
        .filter(|(_, wing)| &wing.owner_nation == nation)
        .map(|(wing_id, _)| wing_id.clone())
        .collect();
    for wing_id in air_wing_ids {
        world.destroy_air_wing(&wing_id).map_err(map_sim_error)?;
    }

    Ok(())
}

/// Removes all fixed attachments, `FieldHq` nodes, and pending decisions owned by `major_power`.
fn disband_major_power_structures_and_decisions(
    world: &mut WorldState,
    major_power: &MajorPowerId,
) -> Result<(), CampaignError> {
    let attachment_ids: Vec<AttachmentId> = world
        .entities()
        .fixed_attachments
        .iter()
        .filter(|(_, attachment)| &attachment.owner_power == major_power)
        .map(|(attachment_id, _)| attachment_id.clone())
        .collect();
    for attachment_id in attachment_ids {
        world
            .remove_fixed_attachment(&attachment_id)
            .map_err(map_sim_error)?;
    }

    let field_hq_ids: Vec<CommandNodeId> = world
        .entities()
        .command_nodes
        .iter()
        .filter(|(_, node)| {
            &node.major_power_id == major_power
                && matches!(node.kind, CommandNodeKind::FieldHq { .. })
        })
        .map(|(node_id, _)| node_id.clone())
        .collect();
    for node_id in field_hq_ids {
        world.remove_field_hq(&node_id).map_err(map_sim_error)?;
    }

    let pending_event_ids: Vec<EventId> = world
        .diplomacy_weather()
        .pending_decisions
        .iter()
        .filter(|(_, owner)| *owner == major_power)
        .map(|(event_id, _)| event_id.clone())
        .collect();
    for event_id in pending_event_ids {
        world
            .clear_pending_decision(&event_id)
            .map_err(map_sim_error)?;
    }
    Ok(())
}

/// Buckets every land [`HexId`] owned by any nation in `conquered_nations` in one `O(H)` pass
/// preserving canonical ascending `HexId` order within each nation bucket.
fn bucket_owned_land_hexes_for_batch(
    world: &WorldState,
    conquered_nations: &BTreeSet<NationId>,
) -> Result<BTreeMap<NationId, Vec<HexId>>, CampaignError> {
    let mut owned_by_nation: BTreeMap<NationId, Vec<HexId>> = BTreeMap::new();
    if conquered_nations.is_empty() {
        return Ok(owned_by_nation);
    }

    let static_hexes = world.static_scenario().static_hexes();
    for (index, dynamic_hex) in world.hexes().iter().enumerate() {
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let Some(static_hex) = static_hexes.get(index) else {
            continue;
        };
        if !static_hex.terrain.is_land() {
            continue;
        }
        let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
        if conquered_nations.contains(owner_nation) {
            let hex_index = u32::try_from(index).map_err(|_| {
                CampaignError::new(
                    CampaignErrorCode::IntegerOverflow,
                    "hex index exceeded u32 bounds",
                )
            })?;
            owned_by_nation
                .entry(owner_nation.clone())
                .or_default()
                .push(HexId(hex_index));
        }
    }
    Ok(owned_by_nation)
}
