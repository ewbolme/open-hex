//! Forces of the power that the engine lets it reinforce, repair or refit this turn.

use sim_core::{EconomyAction, HexCoord, HexId, NationId, RefitEntityRef, UnitTypeId};

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;
use crate::situation::hex_map::HexControl;
use crate::situation::planner_errors::unknown_unit_type;
use crate::situation::theaters::land_coord;
use crate::situation::war_status::controls_nation;

use super::unit_catalogue::{UnitTypeFacts, find_unit_type};

/// Ground unit, ship in port or air wing that stands in supply and has not acted.
#[derive(Debug)]
pub(super) struct MaintainableForce<'a> {
    /// Kind and identifier of the force.
    entity: RefitEntityRef,
    /// Type of the force.
    pub(super) unit_type: UnitTypeFacts<'a>,
    /// Hex of the unit, port or airfield.
    pub(super) hex: HexId,
    /// Strength, or hull points of a ship.
    pub(super) strength_bps: u16,
    /// Tier of the present equipment.
    pub(super) refit_tier: u8,
}

impl MaintainableForce<'_> {
    /// Identifier without the kind of the force, for an order over all kinds.
    pub(super) fn name(&self) -> &str {
        match &self.entity {
            RefitEntityRef::GroundUnit { id } => id.as_str(),
            RefitEntityRef::PortShip { id } => id.as_str(),
            RefitEntityRef::AirWing { id } => id.as_str(),
        }
    }

    /// Tells whether both stand for the same force.
    pub(super) fn is_same_force(&self, other: &Self) -> bool {
        self.entity == other.entity
    }

    /// Action that reinforces or repairs the force by one step.
    pub(super) fn restore_action(&self) -> EconomyAction {
        match self.entity.clone() {
            RefitEntityRef::GroundUnit { id } => EconomyAction::ReinforceGroundUnit { unit_id: id },
            RefitEntityRef::PortShip { id } => EconomyAction::RepairPortShip { ship_id: id },
            RefitEntityRef::AirWing { id } => EconomyAction::ReinforceAirWing { air_wing_id: id },
        }
    }

    /// Action that refits the force to the unlocked tier.
    pub(super) fn refit_action(&self) -> EconomyAction {
        EconomyAction::RefitEntity {
            target: self.entity.clone(),
        }
    }
}

/// Lists the forces of the power that may be maintained. Embarked units and forces that have acted
/// are left out, as the engine refuses both.
pub(super) fn maintainable_forces<'a>(
    input: &PlannerInput<'a>,
    situation: &PowerSituation<'_>,
) -> Result<Vec<MaintainableForce<'a>>, StandardAiError> {
    let mut muster = Muster {
        input,
        situation,
        forces: Vec::new(),
    };
    muster.add_ground_units()?;
    muster.add_port_ships()?;
    muster.add_air_wings()?;
    Ok(muster.forces)
}

/// List of maintainable forces while it is being filled.
struct Muster<'a, 'input> {
    /// Input of the planner.
    input: &'input PlannerInput<'a>,
    /// Situation of the power.
    situation: &'input PowerSituation<'input>,
    /// Forces found so far.
    forces: Vec<MaintainableForce<'a>>,
}

impl Muster<'_, '_> {
    /// Adds the ground units on land that have not acted.
    fn add_ground_units(&mut self) -> Result<(), StandardAiError> {
        for unit in self.input.view.friendly_ground_units.values() {
            let Some(coord) = land_coord(unit).filter(|_| !unit.has_acted) else {
                continue;
            };
            self.add(
                RefitEntityRef::GroundUnit {
                    id: unit.unit_id.clone(),
                },
                &unit.unit_type_id,
                &unit.owner_nation,
                coord,
                (unit.strength_bps, unit.refit_tier),
            )?;
        }
        Ok(())
    }

    /// Adds the ships in port.
    fn add_port_ships(&mut self) -> Result<(), StandardAiError> {
        for ship in self.input.view.friendly_port_ships.values() {
            self.add(
                RefitEntityRef::PortShip {
                    id: ship.ship_id.clone(),
                },
                &ship.unit_type_id,
                &ship.owner_nation,
                ship.port_hex,
                (ship.hp_bps, ship.refit_tier),
            )?;
        }
        Ok(())
    }

    /// Adds the air wings that have not acted.
    fn add_air_wings(&mut self) -> Result<(), StandardAiError> {
        let wings = self.input.view.friendly_air_wings.values();
        for wing in wings.filter(|wing| !wing.has_acted) {
            self.add(
                RefitEntityRef::AirWing {
                    id: wing.air_wing_id.clone(),
                },
                &wing.unit_type_id,
                &wing.owner_nation,
                wing.airfield_hex,
                (wing.strength_bps, wing.refit_tier),
            )?;
        }
        Ok(())
    }

    /// Adds a force with its strength and refit tier if the power controls `owner` and supply reaches
    /// the force at `coord`.
    fn add(
        &mut self,
        entity: RefitEntityRef,
        unit_type_id: &UnitTypeId,
        owner: &NationId,
        coord: HexCoord,
        (strength_bps, refit_tier): (u16, u8),
    ) -> Result<(), StandardAiError> {
        let map = &self.situation.map;
        let supplied_hex = map.grid().id(coord).filter(|&hex| {
            matches!(map.control(hex), HexControl::Own | HexControl::Friendly)
                && map.is_supplied(hex)
        });
        let is_own = controls_nation(self.input.view, self.input.major_power_id, owner);
        let Some(hex) = supplied_hex.filter(|_| is_own) else {
            return Ok(());
        };
        let unit_type = find_unit_type(self.input.scenario, unit_type_id)
            .ok_or_else(|| unknown_unit_type(unit_type_id.as_str()))?;
        self.forces.push(MaintainableForce {
            entity,
            unit_type,
            hex,
            strength_bps,
            refit_tier,
        });
        Ok(())
    }
}
