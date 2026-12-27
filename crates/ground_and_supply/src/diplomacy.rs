//! Shared diplomatic, active-controller, faction-side, and Zone-of-Control query helpers reused
//! across supply propagation, validation, capture reconciliation, combat, and action execution.

use sim_core::{
    DiplomaticStatusView, HexId, MajorPowerId, NationId, PlayableSide, SideDef, SideId,
    StaticScenario, WorldState, odd_q_neighbors,
};

use crate::error::{GroundError, GroundErrorCode, map_sim_error};

/// Resolves the [`PlayableSide`] of `side_id`, returning `None` for neutral or unknown sides.
pub(crate) fn playable_side_for_side_id(
    scenario: &StaticScenario,
    side_id: &SideId,
) -> Option<PlayableSide> {
    match scenario.sides().get(side_id)? {
        SideDef::Playable { side } => Some(*side),
        SideDef::Neutral => None,
    }
}

/// Resolves the [`PlayableSide`] of `power_id`, returning `None` if unknown or non-playable.
pub(crate) fn playable_side_for_power(
    world: &WorldState,
    power_id: &MajorPowerId,
) -> Option<PlayableSide> {
    let power_state = world.diplomacy_weather().major_powers.get(power_id)?;
    playable_side_for_side_id(world.static_scenario(), &power_state.side_id)
}

/// Resolves the current [`SideId`] of `nation` from `world`.
pub(crate) fn side_id_for_nation<'a>(
    world: &'a WorldState,
    nation: &NationId,
) -> Option<&'a SideId> {
    match nation {
        NationId::Major { id } => world
            .diplomacy_weather()
            .major_powers
            .get(id)
            .map(|power| &power.side_id),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .map(|minor| &minor.side_id),
    }
}

/// Returns `true` iff `nation` is spawned and has not capitulated in `diplomacy`.
pub(crate) fn is_nation_active(diplomacy: &impl DiplomaticStatusView, nation: &NationId) -> bool {
    diplomacy
        .nation_diplomatic_status(nation)
        .is_some_and(|status| status.spawned && !status.capitulated)
}

/// Returns `true` iff `hex` is owned by an active (spawned, non-capitulated) nation on `side_id`.
pub(crate) fn is_hex_owned_by_active_side(
    world: &WorldState,
    hex: HexId,
    side_id: &SideId,
) -> bool {
    let Ok(dynamic_hex) = world.hex_dynamic(hex) else {
        return false;
    };
    let Some(owner_slot) = dynamic_hex.owner else {
        return false;
    };
    let Ok(owner_nation) = world.nation_for_slot(owner_slot) else {
        return false;
    };
    world
        .nation_diplomatic_status(owner_nation)
        .is_some_and(|status| status.spawned && !status.capitulated && &status.side_id == side_id)
}

/// Validates that `nation` is spawned and non-capitulated and returns its active non-capitulated
/// controlling [`MajorPowerId`].
pub(crate) fn resolve_active_controller(
    world: &WorldState,
    nation: &NationId,
) -> Result<MajorPowerId, GroundError> {
    let status = world.nation_diplomatic_status(nation).ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "nation does not exist in world state",
        )
    })?;
    if !status.spawned || status.capitulated {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "nation is unspawned or has capitulated",
        ));
    }
    let controller_id = status.controlling_major_power.ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "nation has no controlling major power",
        )
    })?;
    let controller_state = world
        .diplomacy_weather()
        .major_powers
        .get(&controller_id)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "controlling major power does not exist",
            )
        })?;
    if controller_state.capitulated {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "controlling major power has capitulated",
        ));
    }
    Ok(controller_id)
}

/// Validates that `world`'s active power is non-capitulated on its playable side and returns
/// `(active_power, active_side_id)`.
pub(crate) fn resolve_active_power_and_side(
    world: &WorldState,
) -> Result<(MajorPowerId, SideId), GroundError> {
    let active_power = world.turn_meta().active_power.clone();
    let power_state = world
        .diplomacy_weather()
        .major_powers
        .get(&active_power)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "active major power does not exist",
            )
        })?;
    if power_state.capitulated {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "active major power has capitulated",
        ));
    }
    if playable_side_for_side_id(world.static_scenario(), &power_state.side_id)
        != Some(world.turn_meta().active_side)
    {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "active major power does not match active playable side",
        ));
    }
    Ok((active_power, power_state.side_id.clone()))
}

/// Collects all adjacent non-strait land hexes around `center_hex` occupied by a ground unit
/// hostile to `moving_power` (`can_attack_or_raid == true`), sorted in strictly ascending `HexId`
/// order and matching `StaticScenario::is_in_enemy_zoc`'s adjacency rules.
pub(crate) fn adjacent_hostile_zoc_hexes(
    world: &WorldState,
    center_hex: HexId,
    moving_power: &MajorPowerId,
) -> Result<Vec<HexId>, GroundError> {
    let scenario = world.static_scenario();
    let center_static = scenario.static_hex(center_hex).map_err(map_sim_error)?;
    if center_static.terrain.is_sea() {
        return Ok(Vec::new());
    }
    let center_coordinate = scenario.hex_coord(center_hex).map_err(map_sim_error)?;
    let mut contact_hexes: Vec<HexId> = Vec::new();
    for (direction, neighbor_coordinate) in odd_q_neighbors(
        center_coordinate,
        scenario.map_width(),
        scenario.map_height(),
    ) {
        if center_static.has_strait(direction) {
            continue;
        }
        let neighbor_hex = scenario
            .hex_id(neighbor_coordinate)
            .map_err(map_sim_error)?;
        if scenario
            .static_hex(neighbor_hex)
            .map_err(map_sim_error)?
            .terrain
            .is_sea()
        {
            continue;
        }
        let Some(occupant_id) = world.ground_unit_at(neighbor_hex) else {
            continue;
        };
        let Some(occupant) = world.entities().ground_units.get(occupant_id) else {
            continue;
        };
        if world
            .can_attack_or_raid(moving_power, &occupant.owner_nation)
            .map_err(map_sim_error)?
        {
            contact_hexes.push(neighbor_hex);
        }
    }
    contact_hexes.sort_unstable();
    Ok(contact_hexes)
}
