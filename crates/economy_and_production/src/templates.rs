//! Unified read-only unit template resolution across ground, naval, and air scenario catalogs
//! (`G-5`, `G-6`).

use sim_core::{MaterialMap, StaticScenario, TechTrackId, UnitTypeId};

/// Combat domain classifying a unit template in `StaticScenario::unit_types`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnitDomain {
    /// Land-based ground combat unit declared in `unit_types.ground`.
    Ground,
    /// Port-stationed naval vessel declared in `unit_types.naval`.
    Naval,
    /// Airfield-stationed air wing declared in `unit_types.air`.
    Air,
}

/// Borrowed view of shared production and technology attributes across all three unit domains.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UnitTemplateRef<'a> {
    /// Combat domain governing facility and deployment rules.
    pub(crate) domain: UnitDomain,
    /// Total Military IC required to complete queued production.
    pub(crate) ic_cost: i64,
    /// Upfront manpower deducted when queueing production.
    pub(crate) manpower_cost: i64,
    /// Upfront raw materials deducted when queueing production.
    pub(crate) material_costs: &'a MaterialMap,
    /// Optional hardware tech track governing deployed and refit tier upgrades.
    pub(crate) tech_track: Option<&'a TechTrackId>,
}

/// Looks up `unit_type_id` across `ground`, `naval`, and `air` scenario catalogs into a unified
/// [`UnitTemplateRef`], returning `None` when no catalog declares the identifier.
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
