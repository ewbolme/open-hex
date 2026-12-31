//! Phase-1 static `EventEffect` validation, `SpawnUnit` command-node fallback resolution, and
//! conservative `O(1)` `next_entity_seq` headroom checking (`G-2`, `G-4`, `INV-3`, `REV-026`).

use std::collections::BTreeMap;

use sim_core::{
    CommandNodeId, CommandNodeKind, CommandNodeState, EventEffect, HexCoord, MajorPowerId,
    MinorNationId, NationId, StaticScenario, UnitTypeId, WorldState,
};

use crate::error::{CampaignError, CampaignErrorCode};

/// Runs Phase-1 static validation over `effects` against immutable `scenario` registries,
/// excluding `next_entity_seq` headroom and runtime-mutable `command_node_id` lookup.
pub(crate) fn validate_static_effects(
    scenario: &StaticScenario,
    effects: &[EventEffect],
) -> Result<(), CampaignError> {
    for effect in effects {
        validate_single_static_effect(scenario, effect)?;
    }
    Ok(())
}

/// Validates one [`EventEffect`] strictly against immutable `scenario` registries.
fn validate_single_static_effect(
    scenario: &StaticScenario,
    effect: &EventEffect,
) -> Result<(), CampaignError> {
    match effect {
        EventEffect::SetBelligerent {
            nation,
            belligerent,
        } => {
            if !*belligerent {
                return Err(CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "SetBelligerent is strictly one-way and requires belligerent == true",
                ));
            }
            validate_static_nation(scenario, nation)
        }
        EventEffect::DeclareWar { aggressor, target } => {
            validate_static_major(scenario, aggressor)?;
            validate_static_nation(scenario, target)
        }
        EventEffect::AlignMinor {
            minor_nation,
            controlling_major_power,
        }
        | EventEffect::SpawnMinorNation {
            minor_nation,
            controlling_major_power,
        } => {
            validate_static_minor(scenario, minor_nation)?;
            validate_static_major(scenario, controlling_major_power)
        }
        EventEffect::TransferHexes { hexes, new_owner } => {
            validate_static_nation(scenario, new_owner)?;
            for coordinate in hexes {
                validate_static_land_hex(scenario, *coordinate)?;
            }
            Ok(())
        }
        EventEffect::SpawnUnit {
            unit,
            owner_nation,
            command_node_id: _,
        } => {
            validate_static_nation(scenario, owner_nation)?;
            validate_static_unit_type(scenario, &unit.unit_type_id)?;
            validate_static_land_hex(scenario, unit.hex)
        }
        EventEffect::AdjustMorale { nation, .. }
        | EventEffect::AdjustMobilization { nation, .. } => {
            validate_static_nation(scenario, nation)
        }
        EventEffect::SetDecisionFlag { flag, .. } => {
            if !scenario_schema::is_valid_key_string(flag) {
                return Err(CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "SetDecisionFlag contains an invalid flag key",
                ));
            }
            Ok(())
        }
        EventEffect::GrantResources {
            major_power,
            materials,
            fuel,
            manpower,
        } => {
            validate_static_major(scenario, major_power)?;
            if *fuel < 0 || *manpower < 0 || materials.values().any(|amount| *amount < 0) {
                return Err(CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "GrantResources requires non-negative materials, fuel, and manpower",
                ));
            }
            Ok(())
        }
        EventEffect::TriggerVictory { .. } => Ok(()),
    }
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

/// Counts conservative maximum entity spawns for one minor nation's dormant mobilization roster.
pub(crate) fn count_minor_mobilization_spawns(
    scenario: &StaticScenario,
    minor_id: &MinorNationId,
) -> Result<u128, CampaignError> {
    let roster_len = scenario
        .minor_mobilization_forces()
        .get(minor_id)
        .map_or(0, Vec::len);
    widen_usize_to_u128(roster_len)
}

/// Sums conservative maximum entity spawns across all spawning effects in `effects`.
pub(crate) fn count_effect_slice_max_spawns(
    scenario: &StaticScenario,
    effects: &[EventEffect],
) -> Result<u128, CampaignError> {
    let mut total_spawns: u128 = 0;
    for effect in effects {
        let effect_spawns = match effect {
            EventEffect::DeclareWar { target, .. } => match target {
                NationId::Minor { id } => count_minor_mobilization_spawns(scenario, id)?,
                NationId::Major { .. } => 0,
            },
            EventEffect::AlignMinor { minor_nation, .. }
            | EventEffect::SpawnMinorNation { minor_nation, .. } => {
                count_minor_mobilization_spawns(scenario, minor_nation)?
            }
            EventEffect::SpawnUnit { .. } => 1,
            EventEffect::SetBelligerent { .. }
            | EventEffect::TransferHexes { .. }
            | EventEffect::AdjustMorale { .. }
            | EventEffect::AdjustMobilization { .. }
            | EventEffect::SetDecisionFlag { .. }
            | EventEffect::GrantResources { .. }
            | EventEffect::TriggerVictory { .. } => 0,
        };
        total_spawns = checked_add_u128(total_spawns, effect_spawns)?;
    }
    Ok(total_spawns)
}

/// Enforces the pre-commit conservative `O(1)` `next_entity_seq` headroom check whenever
/// `max_new_spawns > 0`, returning [`CampaignErrorCode::IntegerOverflow`] pre-mutation if violated.
pub(crate) fn ensure_next_entity_seq_headroom(
    world: &WorldState,
    max_new_spawns: u128,
) -> Result<(), CampaignError> {
    if max_new_spawns == 0 {
        return Ok(());
    }
    let existing_entities = count_live_entities(world)?;
    let next_sequence = u128::from(world.turn_meta().next_entity_seq);
    let projected_head = checked_add_u128(next_sequence, existing_entities)?;
    let projected_total = checked_add_u128(projected_head, max_new_spawns)?;
    if projected_total >= u128::from(u64::MAX) {
        return Err(CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "next_entity_seq lacks sufficient headroom for entity allocation",
        ));
    }
    Ok(())
}

/// Counts all currently live entities across `world.entities()` using checked `u128` widening.
fn count_live_entities(world: &WorldState) -> Result<u128, CampaignError> {
    let entities = world.entities();
    let mut total = widen_usize_to_u128(entities.ground_units.len())?;
    total = checked_add_u128(total, widen_usize_to_u128(entities.port_ships.len())?)?;
    for task_force in entities.task_forces.values() {
        total = checked_add_u128(total, widen_usize_to_u128(task_force.ships.len())?)?;
    }
    total = checked_add_u128(total, widen_usize_to_u128(entities.air_wings.len())?)?;
    Ok(total)
}

/// Widens a `usize` count into `u128`, mapping conversion failure to `IntegerOverflow`.
pub(crate) fn widen_usize_to_u128(count: usize) -> Result<u128, CampaignError> {
    u128::try_from(count).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "entity count exceeded u128 bounds",
        )
    })
}

/// Adds two `u128` counts with overflow mapped to [`CampaignErrorCode::IntegerOverflow`].
pub(crate) fn checked_add_u128(left: u128, right: u128) -> Result<u128, CampaignError> {
    left.checked_add(right).ok_or_else(|| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "u128 headroom addition overflowed",
        )
    })
}

/// Validates that `major_power` exists in `scenario.major_power_defs()`.
fn validate_static_major(
    scenario: &StaticScenario,
    major_power: &MajorPowerId,
) -> Result<(), CampaignError> {
    if !scenario.major_power_defs().contains_key(major_power) {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "effect references unknown major power identifier",
        ));
    }
    Ok(())
}

/// Validates that `minor_nation` exists in `scenario.minor_nation_defs()`.
fn validate_static_minor(
    scenario: &StaticScenario,
    minor_nation: &MinorNationId,
) -> Result<(), CampaignError> {
    if !scenario.minor_nation_defs().contains_key(minor_nation) {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "effect references unknown minor nation identifier",
        ));
    }
    Ok(())
}

/// Validates that `nation` exists in immutable major or minor faction registries.
fn validate_static_nation(
    scenario: &StaticScenario,
    nation: &NationId,
) -> Result<(), CampaignError> {
    match nation {
        NationId::Major { id } => validate_static_major(scenario, id),
        NationId::Minor { id } => validate_static_minor(scenario, id),
    }
}

/// Validates that `unit_type_id` exists in any domain unit-type registry of `scenario`.
fn validate_static_unit_type(
    scenario: &StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Result<(), CampaignError> {
    let unit_types = scenario.unit_types();
    if unit_types.ground.contains_key(unit_type_id)
        || unit_types.naval.contains_key(unit_type_id)
        || unit_types.air.contains_key(unit_type_id)
    {
        return Ok(());
    }
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "effect references unknown unit type identifier",
    ))
}

/// Validates that `coordinate` is in bounds and refers to a land hex.
fn validate_static_land_hex(
    scenario: &StaticScenario,
    coordinate: HexCoord,
) -> Result<(), CampaignError> {
    let hex_id = scenario.hex_id(coordinate).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "effect references out-of-bounds hex coordinate",
        )
    })?;
    let static_hex = scenario.static_hex(hex_id).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "effect references out-of-bounds hex coordinate",
        )
    })?;
    if !static_hex.terrain.is_land() {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "effect requires a land hex coordinate",
        ));
    }
    Ok(())
}
