//! The theatres of the power with the forces that each of them commands.

use std::collections::BTreeMap;

use fog_of_war::{
    DetailedAirWingView, DetailedGroundUnitView, DetailedPortShipView, DetailedTaskForceView,
    FowView, GroundUnitLocationView,
};
use ground_and_supply::MAX_ENTRENCHMENT;
use sim_core::{
    CommandNodeId, CommandNodeKind, HexCoord, HexId, MajorPowerId, NationId, RoleId, RoleTopology,
};

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;

use super::hex_grid::HexGrid;
use super::theater_roles::commander_role;
use super::war_status::controls_nation;

/// Ground unit of the power that stands on land.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LandUnit<'a> {
    /// What the view shows of the unit.
    pub(crate) unit: &'a DetailedGroundUnitView,
    /// Hex on which the unit stands.
    pub(crate) hex: HexId,
}

impl LandUnit<'_> {
    /// Tells whether the unit has not acted this turn and has movement left.
    pub(crate) fn is_ready(&self) -> bool {
        !self.unit.has_acted && self.unit.movement_points_remaining > 0
    }

    /// Tells whether the engine lets the unit entrench now: it is ready and not yet entrenched as
    /// deeply as a unit can be.
    pub(crate) fn can_entrench(&self) -> bool {
        self.is_ready() && self.unit.entrenchment < MAX_ENTRENCHMENT
    }
}

/// Coordinate of a ground unit on land, or `None` for an embarked one.
pub(crate) fn land_coord(unit: &DetailedGroundUnitView) -> Option<HexCoord> {
    match unit.location {
        GroundUnitLocationView::LandHex { coord } => Some(coord),
        GroundUnitLocationView::Embarked { .. } => None,
    }
}

/// One theatre and everything under its command, its field headquarters included. Each list is in
/// identifier order.
#[derive(Debug)]
pub(crate) struct TheaterForces<'a> {
    /// Command node of the theatre.
    pub(crate) command_node_id: &'a CommandNodeId,
    /// Role of the commander, or the identifier derived for a theatre without one.
    pub(crate) role_id: RoleId,
    /// Ground units on land; embarked units are left out.
    pub(crate) ground_units: Vec<LandUnit<'a>>,
    /// Air wings.
    pub(crate) air_wings: Vec<&'a DetailedAirWingView>,
    /// Task forces at sea.
    pub(crate) task_forces: Vec<&'a DetailedTaskForceView>,
    /// Ships in port.
    pub(crate) port_ships: Vec<&'a DetailedPortShipView>,
}

/// Lists the theatres of the power of `input` in command-node order, with their forces.
pub(crate) fn read_theaters<'a>(
    input: &PlannerInput<'a>,
    grid: HexGrid,
) -> Result<Vec<TheaterForces<'a>>, StandardAiError> {
    let theaters = theaters_without_forces(input.view, input.role_topology, input.major_power_id)?;
    let mut muster = Muster::new(input.view, input.major_power_id, theaters);
    for unit in input.view.friendly_ground_units.values() {
        let Some(coord) = land_coord(unit) else {
            continue;
        };
        let theater = muster.theater_of(&unit.command_node_id, &unit.owner_nation);
        if let Some((theater, hex)) = theater.zip(grid.id(coord)) {
            theater.ground_units.push(LandUnit { unit, hex });
        }
    }
    for wing in input.view.friendly_air_wings.values() {
        if let Some(theater) = muster.theater_of(&wing.command_node_id, &wing.owner_nation) {
            theater.air_wings.push(wing);
        }
    }
    for task_force in input.view.friendly_task_forces.values() {
        let theater = muster.theater_of(&task_force.command_node_id, &task_force.owner_nation);
        if let Some(theater) = theater {
            theater.task_forces.push(task_force);
        }
    }
    for ship in input.view.friendly_port_ships.values() {
        if let Some(theater) = muster.theater_of(&ship.command_node_id, &ship.owner_nation) {
            theater.port_ships.push(ship);
        }
    }
    Ok(muster.theaters)
}

/// Lists the theatres of `power` in command-node order, each with its role and without forces.
fn theaters_without_forces<'a>(
    view: &'a FowView,
    role_topology: &RoleTopology,
    power: &MajorPowerId,
) -> Result<Vec<TheaterForces<'a>>, StandardAiError> {
    view.friendly_command_nodes
        .iter()
        .filter(|(_, node)| {
            node.major_power_id == *power
                && matches!(node.kind, CommandNodeKind::TheaterBranchCommand)
        })
        .map(|(command_node_id, _)| {
            Ok(TheaterForces {
                command_node_id,
                role_id: commander_role(role_topology, power, command_node_id)?,
                ground_units: Vec::new(),
                air_wings: Vec::new(),
                task_forces: Vec::new(),
                port_ships: Vec::new(),
            })
        })
        .collect()
}

/// Theatres that are being given their forces.
struct Muster<'a, 'input> {
    /// View that the forces come from.
    view: &'a FowView,
    /// Power that owns the theatres.
    power: &'input MajorPowerId,
    /// Theatres in command-node order.
    theaters: Vec<TheaterForces<'a>>,
    /// Position in `theaters` by command node: of each theatre and of the headquarters below it.
    theater_index: BTreeMap<&'a CommandNodeId, usize>,
}

impl<'a, 'input> Muster<'a, 'input> {
    /// Prepares the lookup of `theaters` by command node.
    fn new(
        view: &'a FowView,
        power: &'input MajorPowerId,
        theaters: Vec<TheaterForces<'a>>,
    ) -> Self {
        let mut theater_index: BTreeMap<&CommandNodeId, usize> = theaters
            .iter()
            .enumerate()
            .map(|(index, theater)| (theater.command_node_id, index))
            .collect();
        for (command_node_id, node) in &view.friendly_command_nodes {
            // The parent of a field headquarters is always a theatre of the same power.
            let parent = node.parent.as_ref();
            let index = parent.and_then(|parent| theater_index.get(parent).copied());
            if let Some(index) = index {
                theater_index.insert(command_node_id, index);
            }
        }
        Self {
            view,
            power,
            theaters,
            theater_index,
        }
    }

    /// Finds the theatre that commands a force of `owner` under `command_node_id`.
    fn theater_of(
        &mut self,
        command_node_id: &CommandNodeId,
        owner: &NationId,
    ) -> Option<&mut TheaterForces<'a>> {
        let index = *self.theater_index.get(command_node_id)?;
        if !controls_nation(self.view, self.power, owner) {
            return None;
        }
        self.theaters.get_mut(index)
    }
}
