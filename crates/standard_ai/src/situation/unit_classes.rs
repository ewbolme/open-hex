//! Classes of air wings and ships, read from the statistics of their types so that the rules hold
//! for any pack. Names of unit types are never looked at.

use sim_core::{AirWingTypeDef, NavalShipClass, NavalShipTypeDef, StaticScenario, UnitTypeId};

/// What an air wing is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AirWingClass {
    /// Attacks aircraft best.
    Fighter,
    /// Attacks ground units best.
    TacticalBomber,
    /// Bombs industry best.
    StrategicBomber,
    /// Attacks ships best.
    NavalPatrol,
}

/// What a ship can do for or against a convoy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShipClass {
    /// Light warship that can fight submarines.
    Escort,
    /// Submarine, which raids convoys.
    Raider,
    /// Transport, which does neither.
    Transport,
    /// Any other warship.
    OtherWarship,
}

/// Class of the air wing type `unit_type_id`, or `None` when the scenario has no such type.
pub(crate) fn air_wing_class(
    scenario: &StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Option<AirWingClass> {
    let wing_type = scenario.unit_types().air.get(unit_type_id)?;
    Some(class_of_wing_type(wing_type))
}

/// Class of the ship type `unit_type_id`, or `None` when the scenario has no such type.
pub(crate) fn ship_class(
    scenario: &StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Option<ShipClass> {
    let ship_type = scenario.unit_types().naval.get(unit_type_id)?;
    Some(class_of_ship_type(ship_type))
}

/// Finds the strongest value of a wing type; of equal values the first in the order of
/// [`AirWingClass`] counts.
fn class_of_wing_type(wing_type: &AirWingTypeDef) -> AirWingClass {
    let strongest = wing_type
        .air_attack
        .max(wing_type.ground_attack)
        .max(wing_type.strategic_bombing)
        .max(wing_type.naval_attack);
    if wing_type.air_attack == strongest {
        AirWingClass::Fighter
    } else if wing_type.ground_attack == strongest {
        AirWingClass::TacticalBomber
    } else if wing_type.strategic_bombing == strongest {
        AirWingClass::StrategicBomber
    } else {
        AirWingClass::NavalPatrol
    }
}

/// Reads the class of a ship type from its hull class and its value against submarines.
fn class_of_ship_type(ship_type: &NavalShipTypeDef) -> ShipClass {
    match ship_type.ship_class {
        NavalShipClass::Submarine => ShipClass::Raider,
        NavalShipClass::Transport => ShipClass::Transport,
        NavalShipClass::Surface if ship_type.asw > 0 => ShipClass::Escort,
        NavalShipClass::Surface | NavalShipClass::Capital | NavalShipClass::Carrier => {
            ShipClass::OtherWarship
        }
    }
}
