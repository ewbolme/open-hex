//! Phase-1 static [`EventEffect`] and minor mobilization-roster validation strictly against
//! immutable [`StaticScenario`] registries (`G-2`, `G-4`, `INV-3`).

use sim_core::{
    EventEffect, HexCoord, MajorPowerId, MinorNationId, NationId, StaticScenario, UnitTypeId,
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

/// Validates every unit type and target land hex in `minor_id`'s dormant mobilization roster
/// before any world mutation occurs (`CINV-4`).
pub(crate) fn validate_minor_mobilization_roster(
    scenario: &StaticScenario,
    minor_id: &MinorNationId,
) -> Result<(), CampaignError> {
    let Some(roster) = scenario.minor_mobilization_forces().get(minor_id) else {
        return Ok(());
    };
    for unit_def in roster {
        validate_static_unit_type(scenario, &unit_def.unit_type_id)?;
        validate_static_land_hex(scenario, unit_def.hex)?;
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
            validate_static_nation(scenario, target)?;
            if let NationId::Minor { id } = target {
                validate_minor_mobilization_roster(scenario, id)?;
            }
            Ok(())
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
            validate_static_major(scenario, controlling_major_power)?;
            validate_minor_mobilization_roster(scenario, minor_nation)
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
pub(crate) fn validate_static_nation(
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
