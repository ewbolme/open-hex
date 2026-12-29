//! Shared diplomatic ownership, friendly-access classification, unit-template resolution, and
//! trusted-host phase guard helpers reused across economy modules (`INV-2`, `INV-3`).

use fog_of_war::{ValidationError, ValidationErrorCode, ValidationView};
use sim_core::{
    CommandNodeId, DiplomaticStatusView, HexId, MajorPowerId, MajorPowerState, MaterialMap,
    NationId, StaticScenario, TechTrackId, UnitTypeId, WorldState, can_share_friendly_access,
};

use crate::error::{EconomyError, EconomyErrorCode, map_sim_error};

/// Combat domain of a unit type template declared in `StaticScenario::unit_types`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnitDomain {
    /// Primary ground combat unit (`unit_types.ground`).
    Ground,
    /// Port-stationed naval ship (`unit_types.naval`).
    Naval,
    /// Airfield-stationed air wing (`unit_types.air`).
    Air,
}

/// Unified read-only view over shared economy fields across ground, naval, and air unit templates.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UnitTemplateRef<'a> {
    /// Combat domain of the unit template.
    pub(crate) domain: UnitDomain,
    /// Production IC cost.
    pub(crate) ic_cost: i64,
    /// Upfront manpower production cost.
    pub(crate) manpower_cost: i64,
    /// Upfront raw material production costs.
    pub(crate) material_costs: &'a MaterialMap,
    /// Optional hardware tech track governing tier upgrades.
    pub(crate) tech_track: Option<&'a TechTrackId>,
}

/// Resolves a `unit_type_id` across `ground`, `naval`, and `air` catalogs into a unified
/// [`UnitTemplateRef`].
pub(crate) fn resolve_unit_template<'a>(
    scenario: &'a StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Option<UnitTemplateRef<'a>> {
    let unit_types = scenario.unit_types();
    if let Some(ground_definition) = unit_types.ground.get(unit_type_id) {
        return Some(UnitTemplateRef {
            domain: UnitDomain::Ground,
            ic_cost: ground_definition.ic_cost,
            manpower_cost: ground_definition.manpower_cost,
            material_costs: &ground_definition.material_costs,
            tech_track: ground_definition.tech_track.as_ref(),
        });
    }
    if let Some(naval_definition) = unit_types.naval.get(unit_type_id) {
        return Some(UnitTemplateRef {
            domain: UnitDomain::Naval,
            ic_cost: naval_definition.ic_cost,
            manpower_cost: naval_definition.manpower_cost,
            material_costs: &naval_definition.material_costs,
            tech_track: naval_definition.tech_track.as_ref(),
        });
    }
    let air_definition = unit_types.air.get(unit_type_id)?;
    Some(UnitTemplateRef {
        domain: UnitDomain::Air,
        ic_cost: air_definition.ic_cost,
        manpower_cost: air_definition.manpower_cost,
        material_costs: &air_definition.material_costs,
        tech_track: air_definition.tech_track.as_ref(),
    })
}

/// Returns `true` iff `nation` exists, is spawned and non-capitulated, and is strictly controlled
/// by `power` (either `power` itself or an active aligned minor controlled by `power`).
pub(crate) fn is_actively_controlled_by_power(
    diplomacy: &impl DiplomaticStatusView,
    nation: &NationId,
    power: &MajorPowerId,
) -> bool {
    diplomacy
        .nation_diplomatic_status(nation)
        .is_some_and(|status| {
            status.spawned
                && !status.capitulated
                && status.controlling_major_power.as_ref() == Some(power)
        })
}

/// Returns `true` iff `nation` exists and has capitulated in `world`.
pub(crate) fn is_nation_capitulated(world: &WorldState, nation: &NationId) -> bool {
    world
        .nation_diplomatic_status(nation)
        .is_some_and(|status| status.capitulated)
}

/// Checks `world.turn_meta().victor.is_none()`, failing closed with [`EconomyErrorCode::MatchEnded`].
pub(crate) fn ensure_match_active(world: &WorldState) -> Result<(), EconomyError> {
    if world.turn_meta().victor.is_some() {
        return Err(EconomyError::new(
            EconomyErrorCode::MatchEnded,
            "campaign has already ended with a declared victor",
        ));
    }
    Ok(())
}

/// Validates that `power` exists and has not capitulated in `world`, returning its runtime state.
pub(crate) fn ensure_active_major_power<'a>(
    world: &'a WorldState,
    power: &MajorPowerId,
) -> Result<&'a MajorPowerState, EconomyError> {
    let power_state = world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "major power does not exist in world state",
            )
        })?;
    if power_state.capitulated {
        return Err(EconomyError::new(
            EconomyErrorCode::InactivePower,
            "major power has capitulated",
        ));
    }
    Ok(power_state)
}

/// Resolves the dynamic owning [`NationId`] of `hex_id` in `world`, returning `None` when unowned.
pub(crate) fn hex_owner_nation(
    world: &WorldState,
    hex_id: HexId,
) -> Result<Option<&NationId>, EconomyError> {
    let dynamic_hex = world.hex_dynamic(hex_id).map_err(map_sim_error)?;
    let Some(owner_slot) = dynamic_hex.owner else {
        return Ok(None);
    };
    let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
    Ok(Some(owner_nation))
}

/// Resolves the immutable land `capital_hex` of `nation` from `world.diplomacy_weather()`.
pub(crate) fn nation_capital_hex(
    world: &WorldState,
    nation: &NationId,
) -> Result<HexId, EconomyError> {
    match nation {
        NationId::Major { id } => world
            .diplomacy_weather()
            .major_powers
            .get(id)
            .map(|power| power.capital_hex)
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "major power missing from diplomacy state",
                )
            }),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .map(|minor| minor.capital_hex)
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "minor nation missing from diplomacy state",
                )
            }),
    }
}

/// Resolves the optional aligned-minor `default_command_node_id` for `nation` (`None` for majors).
pub(crate) fn nation_default_command_node<'a>(
    world: &'a WorldState,
    nation: &NationId,
) -> Option<&'a CommandNodeId> {
    match nation {
        NationId::Major { .. } => None,
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .and_then(|minor| minor.default_command_node_id.as_ref()),
    }
}

/// Validates friendly access to a hex owned by `hex_owner` inside `EconomyActionValidator`,
/// mapping same-side pre-war neutral denials to `BelligerentRequired` (`RSK-121`) and all other
/// denials (including unowned, enemy, or capitulated owners) to `NotOwnedByActivePower`.
pub(crate) fn validate_hex_friendly_access(
    view: &ValidationView<'_>,
    active_power: &MajorPowerId,
    hex_owner: Option<&NationId>,
) -> Result<(), ValidationError> {
    let Some(owner_nation) = hex_owner else {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "target hex is unowned",
        ));
    };
    let has_access = can_share_friendly_access(view, active_power, owner_nation).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "target hex owner does not exist in diplomatic view",
        )
    })?;
    if has_access {
        return Ok(());
    }

    let active_nation = NationId::Major {
        id: active_power.clone(),
    };
    let is_same_side_prewar_denial = view
        .nation_diplomatic_status(&active_nation)
        .zip(view.nation_diplomatic_status(owner_nation))
        .is_some_and(|(active_status, owner_status)| {
            active_status.spawned
                && !active_status.capitulated
                && owner_status.spawned
                && !owner_status.capitulated
                && active_status.side_id == owner_status.side_id
                && !(active_status.belligerent && owner_status.belligerent)
        });
    if is_same_side_prewar_denial {
        Err(ValidationError::new(
            ValidationErrorCode::BelligerentRequired,
            "cross-power same-side access requires both nations to be belligerent",
        ))
    } else {
        Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "target hex is not accessible to the active major power",
        ))
    }
}
