//! Prices and technology of unit types, in one form for ground units, air wings and ships.

use sim_core::{
    AirWingTypeDef, GroundUnitTypeDef, MaterialMap, NavalShipTypeDef, StaticScenario, TechTrackId,
    UnitTypeId,
};

/// Force class whose share in the forces of a power production keeps up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ForceClass {
    /// Ground units.
    Ground,
    /// Air wings.
    Air,
    /// Ships, in port or at sea.
    Naval,
}

/// What the strategic rules read of a unit type.
#[derive(Debug, Clone, Copy)]
pub(super) struct UnitTypeFacts<'a> {
    /// Identifier of the type.
    pub(super) unit_type_id: &'a UnitTypeId,
    /// Force class of the type.
    pub(super) class: ForceClass,
    /// Industrial capacity that a new item takes until it is finished.
    pub(super) capacity_cost: i64,
    /// Manpower of a new item.
    pub(super) manpower_cost: i64,
    /// Raw materials of a new item.
    pub(super) material_costs: &'a MaterialMap,
    /// Raw materials of a refit; a reinforcement takes a part of them.
    pub(super) refit_material_costs: &'a MaterialMap,
    /// Technology track whose unlocked tier a refit brings.
    pub(super) tech_track: Option<&'a TechTrackId>,
}

/// Looks up `unit_type_id`, or returns `None` when the scenario has no such type.
pub(super) fn find_unit_type<'a>(
    scenario: &'a StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Option<UnitTypeFacts<'a>> {
    let catalogue = scenario.unit_types();
    let ground = catalogue
        .ground
        .get_key_value(unit_type_id)
        .map(ground_type);
    ground
        .or_else(|| catalogue.air.get_key_value(unit_type_id).map(wing_type))
        .or_else(|| catalogue.naval.get_key_value(unit_type_id).map(ship_type))
}

/// Lists the unit types of `class` in identifier order.
pub(super) fn unit_types_of_class(
    scenario: &StaticScenario,
    class: ForceClass,
) -> Vec<UnitTypeFacts<'_>> {
    let catalogue = scenario.unit_types();
    match class {
        ForceClass::Ground => catalogue.ground.iter().map(ground_type).collect(),
        ForceClass::Air => catalogue.air.iter().map(wing_type).collect(),
        ForceClass::Naval => catalogue.naval.iter().map(ship_type).collect(),
    }
}

/// Reads a ground unit type.
fn ground_type<'a>(
    (unit_type_id, definition): (&'a UnitTypeId, &'a GroundUnitTypeDef),
) -> UnitTypeFacts<'a> {
    UnitTypeFacts {
        unit_type_id,
        class: ForceClass::Ground,
        capacity_cost: definition.ic_cost,
        manpower_cost: definition.manpower_cost,
        material_costs: &definition.material_costs,
        refit_material_costs: &definition.refit_material_costs,
        tech_track: definition.tech_track.as_ref(),
    }
}

/// Reads an air wing type.
fn wing_type<'a>(
    (unit_type_id, definition): (&'a UnitTypeId, &'a AirWingTypeDef),
) -> UnitTypeFacts<'a> {
    UnitTypeFacts {
        unit_type_id,
        class: ForceClass::Air,
        capacity_cost: definition.ic_cost,
        manpower_cost: definition.manpower_cost,
        material_costs: &definition.material_costs,
        refit_material_costs: &definition.refit_material_costs,
        tech_track: definition.tech_track.as_ref(),
    }
}

/// Reads a ship type.
fn ship_type<'a>(
    (unit_type_id, definition): (&'a UnitTypeId, &'a NavalShipTypeDef),
) -> UnitTypeFacts<'a> {
    UnitTypeFacts {
        unit_type_id,
        class: ForceClass::Naval,
        capacity_cost: definition.ic_cost,
        manpower_cost: definition.manpower_cost,
        material_costs: &definition.material_costs,
        refit_material_costs: &definition.refit_material_costs,
        tech_track: definition.tech_track.as_ref(),
    }
}
