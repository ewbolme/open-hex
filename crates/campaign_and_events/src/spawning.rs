//! Deterministic 2-tier unit placement, `SpawnUnit` operational command-node fallback, and
//! dormant minor mobilization spawning (`G-3`, `G-4`, `INV-1`, `INV-4`).

use std::collections::BTreeMap;

use sim_core::{
    AirWingState, BPS_SCALE, CommandNodeId, CommandNodeKind, CommandNodeState, GroundUnitLocation,
    GroundUnitState, HexCoord, HexId, MajorPowerId, MinorNationId, MobilizationUnitDef, NationId,
    PortShipState, TechTrackId, UnitTypeId, VeterancyXp, WorldState, can_share_friendly_access,
};

use crate::error::{CampaignError, CampaignErrorCode, map_sim_error};
use crate::hex_search::find_nearest_ring_hex;
use crate::hex_transfer::resolve_hex_owner;

/// Unit domain resolved from immutable `StaticScenario::unit_types()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpawnDomain {
    /// Land combat unit requiring an unoccupied friendly land hex.
    Ground,
    /// Naval ship stationed in a friendly coastal land hex with `port_level > 0`.
    NavalPort,
    /// Air wing stationed in a friendly land hex with `airfield_level > 0`.
    Air,
}

/// Resolves an operational (`TheaterBranchCommand` or `FieldHq`) command node for `controller`
/// using the §2.3.3 #6 fallback chain (`requested -> owner_default -> lowest theater -> lowest HQ`).
pub(crate) fn resolve_spawn_command_node(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    controller: &MajorPowerId,
    requested: Option<&CommandNodeId>,
    owner_default: Option<&CommandNodeId>,
) -> Option<CommandNodeId> {
    if let Some(candidate) = requested
        && is_operational_node_for_power(command_nodes, candidate, controller)
    {
        return Some(candidate.clone());
    }
    if let Some(candidate) = owner_default
        && is_operational_node_for_power(command_nodes, candidate, controller)
    {
        return Some(candidate.clone());
    }
    if let Some(theater_id) = command_nodes.iter().find_map(|(node_id, node_state)| {
        (&node_state.major_power_id == controller
            && matches!(node_state.kind, CommandNodeKind::TheaterBranchCommand))
        .then(|| node_id.clone())
    }) {
        return Some(theater_id);
    }
    command_nodes.iter().find_map(|(node_id, node_state)| {
        (&node_state.major_power_id == controller
            && matches!(node_state.kind, CommandNodeKind::FieldHq { .. }))
        .then(|| node_id.clone())
    })
}

/// Returns `true` iff `node_id` exists in `command_nodes`, belongs to `controller`, and is an
/// operational `TheaterBranchCommand` or `FieldHq` node.
fn is_operational_node_for_power(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    node_id: &CommandNodeId,
    controller: &MajorPowerId,
) -> bool {
    command_nodes.get(node_id).is_some_and(|node_state| {
        &node_state.major_power_id == controller
            && matches!(
                node_state.kind,
                CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
            )
    })
}

/// Spawns every unit in `minor_id`'s canonically ordered dormant mobilization roster attached
/// to `command_node_id`, skipping individual units gracefully when zero eligible hexes exist.
pub(crate) fn spawn_mobilization_roster(
    world: &mut WorldState,
    minor_id: &MinorNationId,
    controller: &MajorPowerId,
    command_node_id: &CommandNodeId,
) -> Result<(), CampaignError> {
    let roster: Vec<MobilizationUnitDef> = world
        .static_scenario()
        .minor_mobilization_forces()
        .get(minor_id)
        .cloned()
        .unwrap_or_default();
    let owner_nation = NationId::Minor {
        id: minor_id.clone(),
    };
    for unit_def in &roster {
        spawn_mobilized_or_event_unit(world, unit_def, &owner_nation, controller, command_node_id)?;
    }
    Ok(())
}

/// Resolves 2-tier hex placement and tech tier, then spawns one mobilized or event-declared unit.
pub(crate) fn spawn_mobilized_or_event_unit(
    world: &mut WorldState,
    unit_def: &MobilizationUnitDef,
    owner_nation: &NationId,
    controller: &MajorPowerId,
    command_node_id: &CommandNodeId,
) -> Result<(), CampaignError> {
    let (domain, tech_track) = resolve_spawn_domain_and_track(world, &unit_def.unit_type_id)?;
    let Some(target_hex) = resolve_spawn_hex(world, controller, unit_def.hex, domain)? else {
        return Ok(());
    };
    let deployed_tier = match tech_track {
        Some(track) => world
            .unlocked_tech_tier(controller, &track)
            .map_err(map_sim_error)?,
        None => 0,
    };

    match domain {
        SpawnDomain::Ground => spawn_ground_unit_from_def(
            world,
            &unit_def.unit_type_id,
            owner_nation,
            command_node_id,
            target_hex,
            deployed_tier,
        ),
        SpawnDomain::NavalPort => spawn_port_ship_from_def(
            world,
            &unit_def.unit_type_id,
            owner_nation,
            command_node_id,
            target_hex,
            deployed_tier,
        ),
        SpawnDomain::Air => spawn_air_wing_from_def(
            world,
            &unit_def.unit_type_id,
            owner_nation,
            command_node_id,
            target_hex,
            deployed_tier,
        ),
    }
}

/// Allocates and deploys one full-strength ground unit onto `target_hex` at `deployed_tier`.
fn spawn_ground_unit_from_def(
    world: &mut WorldState,
    unit_type_id: &UnitTypeId,
    owner_nation: &NationId,
    command_node_id: &CommandNodeId,
    target_hex: HexId,
    deployed_tier: u8,
) -> Result<(), CampaignError> {
    let movement_points = world
        .static_scenario()
        .effective_ground_stats(unit_type_id, deployed_tier)
        .map_err(map_sim_error)?
        .movement_points;
    let unit_id = world.allocate_unit_id().map_err(map_sim_error)?;
    world
        .spawn_ground_unit(
            unit_id,
            GroundUnitState {
                unit_type_id: unit_type_id.clone(),
                owner_nation: owner_nation.clone(),
                command_node_id: command_node_id.clone(),
                location: GroundUnitLocation::LandHex { hex: target_hex },
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: movement_points,
                has_acted: false,
                refit_tier: deployed_tier,
            },
        )
        .map_err(map_sim_error)
}

/// Allocates and stations one full-strength port ship at `target_hex` at `deployed_tier`.
fn spawn_port_ship_from_def(
    world: &mut WorldState,
    unit_type_id: &UnitTypeId,
    owner_nation: &NationId,
    command_node_id: &CommandNodeId,
    target_hex: HexId,
    deployed_tier: u8,
) -> Result<(), CampaignError> {
    let ship_id = world.allocate_ship_id().map_err(map_sim_error)?;
    world
        .add_port_ship(
            ship_id,
            PortShipState {
                unit_type_id: unit_type_id.clone(),
                owner_nation: owner_nation.clone(),
                command_node_id: command_node_id.clone(),
                port_hex: target_hex,
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: deployed_tier,
            },
        )
        .map_err(map_sim_error)
}

/// Allocates and stations one full-strength air wing at `target_hex` at `deployed_tier`.
fn spawn_air_wing_from_def(
    world: &mut WorldState,
    unit_type_id: &UnitTypeId,
    owner_nation: &NationId,
    command_node_id: &CommandNodeId,
    target_hex: HexId,
    deployed_tier: u8,
) -> Result<(), CampaignError> {
    let air_wing_id = world.allocate_air_wing_id().map_err(map_sim_error)?;
    world
        .add_air_wing(
            air_wing_id,
            AirWingState {
                unit_type_id: unit_type_id.clone(),
                owner_nation: owner_nation.clone(),
                command_node_id: command_node_id.clone(),
                airfield_hex: target_hex,
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: deployed_tier,
                directive: None,
                has_acted: false,
            },
        )
        .map_err(map_sim_error)
}

/// Resolves the [`SpawnDomain`] and optional [`TechTrackId`] for `unit_type_id`.
fn resolve_spawn_domain_and_track(
    world: &WorldState,
    unit_type_id: &UnitTypeId,
) -> Result<(SpawnDomain, Option<TechTrackId>), CampaignError> {
    let unit_types = world.static_scenario().unit_types();
    if let Some(ground_def) = unit_types.ground.get(unit_type_id) {
        return Ok((SpawnDomain::Ground, ground_def.tech_track.clone()));
    }
    if let Some(naval_def) = unit_types.naval.get(unit_type_id) {
        return Ok((SpawnDomain::NavalPort, naval_def.tech_track.clone()));
    }
    if let Some(air_def) = unit_types.air.get(unit_type_id) {
        return Ok((SpawnDomain::Air, air_def.tech_track.clone()));
    }
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "unit type identifier does not exist in scenario definitions",
    ))
}

/// Resolves Tier-1 declared `preferred_coord` or Tier-2 nearest eligible land hex via bounded search.
fn resolve_spawn_hex(
    world: &WorldState,
    controller: &MajorPowerId,
    preferred_coord: HexCoord,
    domain: SpawnDomain,
) -> Result<Option<HexId>, CampaignError> {
    let scenario = world.static_scenario();
    let preferred_hex = scenario.hex_id(preferred_coord).map_err(map_sim_error)?;
    if is_hex_eligible_for_spawn(world, controller, preferred_hex, domain)? {
        return Ok(Some(preferred_hex));
    }
    find_nearest_ring_hex(scenario, preferred_coord, |candidate_hex| {
        is_hex_eligible_for_spawn(world, controller, candidate_hex, domain)
    })
}

/// Returns `true` iff `hex_id` is a friendly-accessible land hex meeting `domain`'s constraints.
fn is_hex_eligible_for_spawn(
    world: &WorldState,
    controller: &MajorPowerId,
    hex_id: HexId,
    domain: SpawnDomain,
) -> Result<bool, CampaignError> {
    let static_hex = world
        .static_scenario()
        .static_hex(hex_id)
        .map_err(map_sim_error)?;
    if !static_hex.terrain.is_land() {
        return Ok(false);
    }
    match domain {
        SpawnDomain::Ground if world.ground_unit_at(hex_id).is_some() => return Ok(false),
        SpawnDomain::NavalPort if static_hex.port_level == 0 => return Ok(false),
        SpawnDomain::Air if static_hex.airfield_level == 0 => return Ok(false),
        SpawnDomain::Ground | SpawnDomain::NavalPort | SpawnDomain::Air => {}
    }
    let Some(owner_nation) = resolve_hex_owner(world, hex_id)? else {
        return Ok(false);
    };
    can_share_friendly_access(world.diplomacy_weather(), controller, &owner_nation)
        .map_err(map_sim_error)
}
