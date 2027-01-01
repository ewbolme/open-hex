//! Hand-out of the convoy duties to the task forces and port ships of the whole power.
//!
//! It depends on the situation of the power only and not on the theatre being planned, so every
//! duty has the same single owner in every call of a turn.

use std::collections::BTreeSet;

use fog_of_war::{DetailedPortShipView, DetailedTaskForceView};
use sim_core::{CommandNodeId, HexId, ShipId, TaskForceId, UnitTypeId};
use tactical_executor::{MAX_SHIPS_PER_FLEET, NavalObjective};

use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;
use crate::situation::routes::RouteField;
use crate::situation::theaters::TheaterForces;
use crate::situation::unit_classes::ship_class;
use crate::situation::war_status::major_nation;

use super::convoy_duties::{ConvoyDuty, convoy_duties};
use super::task_force_order::order_to_duty;

/// Order that carries out a duty, with the theatre that commands the ships.
pub(super) struct DutyOrder<'a> {
    /// Command node of the theatre that owns the duty.
    pub(super) command_node_id: &'a CommandNodeId,
    /// What the ships are told to do.
    pub(super) objective: NavalObjective,
}

/// Gives each duty of the power to its nearest free task force at sea or, when none is free for it,
/// to ships in port that form one. The orders come in route identifier order; a duty that nobody
/// can take has none.
pub(super) fn hand_out_duties<'a>(
    input: &PlannerInput<'a>,
    situation: &PowerSituation<'a>,
) -> Vec<DutyOrder<'a>> {
    let mut roster = DutyRoster {
        input,
        situation,
        assigned_task_forces: BTreeSet::new(),
        assigned_ships: BTreeSet::new(),
    };
    convoy_duties(input, situation)
        .iter()
        .filter_map(|duty| {
            roster
                .send_task_force(duty)
                .or_else(|| roster.assemble_task_force(duty))
        })
        .collect()
}

/// Duties handed out so far.
struct DutyRoster<'facts, 'a> {
    /// Input of the planner.
    input: &'facts PlannerInput<'a>,
    /// Forces and sea routes of the power.
    situation: &'facts PowerSituation<'a>,
    /// Task forces that have a duty this turn.
    assigned_task_forces: BTreeSet<&'a TaskForceId>,
    /// Port ships that form a task force this turn.
    assigned_ships: BTreeSet<&'a ShipId>,
}

impl<'facts, 'a> DutyRoster<'facts, 'a> {
    /// Gives `duty` to the free task force with the shortest sea route to it, ties by identifier.
    fn send_task_force(&mut self, duty: &ConvoyDuty<'_>) -> Option<DutyOrder<'a>> {
        let (_, _, task_force, command_node_id) = self
            .forces()
            .flat_map(|forces| {
                let task_forces = forces.task_forces.iter();
                task_forces.map(|&task_force| (task_force, forces.command_node_id))
            })
            .filter(|(task_force, _)| self.is_free_for(task_force, duty))
            .filter_map(|(task_force, command_node_id)| {
                let sea_hex = self.situation.map.grid().id(task_force.sea_hex)?;
                let steps = self.routes_to(duty)?.steps_from(sea_hex)?;
                Some((
                    steps,
                    &task_force.task_force_id,
                    task_force,
                    command_node_id,
                ))
            })
            .min_by_key(|&(steps, task_force_id, _, _)| (steps, task_force_id))?;
        let objective = order_to_duty(
            self.input.scenario,
            &self.situation.map,
            self.routes_to(duty)?,
            task_force,
            duty,
        )?;
        self.assigned_task_forces.insert(&task_force.task_force_id);
        Some(DutyOrder {
            command_node_id,
            objective,
        })
    }

    /// Lets the suitable ships of one theatre in the port nearest to `duty` form a task force, ties
    /// by command node and then by port. It gets its first order next turn.
    fn assemble_task_force(&mut self, duty: &ConvoyDuty<'_>) -> Option<DutyOrder<'a>> {
        let (_, command_node_id, port, forces) = self
            .forces()
            .flat_map(|forces| {
                let ships = self.ships_for(forces, duty);
                ships.map(move |ship| (ship.port_hex, forces))
            })
            .filter_map(|(port_hex, forces)| {
                let port = self.situation.map.grid().id(port_hex)?;
                let steps = self.routes_to(duty)?.steps_from(port)?;
                Some((steps, forces.command_node_id, port, forces))
            })
            .min_by_key(|&(steps, command_node_id, port, _)| (steps, command_node_id, port))?;
        let sea_hex = self.routes_to(duty)?.point_ahead(port, 1)?;
        let ship_ids = self.ships_in_port(forces, port, duty);
        self.assigned_ships.extend(ship_ids.iter().copied());
        Some(DutyOrder {
            command_node_id,
            objective: NavalObjective::AssembleFleet {
                port_hex: self.situation.map.coord(port),
                ship_ids: ship_ids.into_iter().cloned().collect(),
                sea_hex: self.situation.map.coord(sea_hex),
                owner_nation: major_nation(self.input.major_power_id),
            },
        })
    }

    /// Forces of every theatre of the power, in command-node order.
    fn forces(&self) -> impl Iterator<Item = &'facts TheaterForces<'a>> + use<'facts, 'a> {
        let situation = self.situation;
        situation.theaters.iter().map(|theater| &theater.forces)
    }

    /// Sea routes to the convoy route of `duty`; the situation searches them once.
    fn routes_to(&self, duty: &ConvoyDuty<'_>) -> Option<&'facts RouteField> {
        let situation = self.situation;
        situation
            .convoy_sea_routes
            .routes_to(&situation.map, duty.route_id)
    }

    /// Tells whether `task_force` has no duty yet and holds a ship suitable for `duty`.
    fn is_free_for(&self, task_force: &DetailedTaskForceView, duty: &ConvoyDuty<'_>) -> bool {
        let mut ships = task_force.ships.iter();
        !self
            .assigned_task_forces
            .contains(&task_force.task_force_id)
            && ships.any(|ship| self.is_suitable(&ship.unit_type_id, duty))
    }

    /// Tells whether ships of the type `unit_type_id` are suitable for `duty`.
    fn is_suitable(&self, unit_type_id: &UnitTypeId, duty: &ConvoyDuty<'_>) -> bool {
        ship_class(self.input.scenario, unit_type_id) == Some(duty.ship_class)
    }

    /// Port ships of `forces` that are suitable for `duty` and have none yet, in identifier order.
    fn ships_for(
        &self,
        forces: &'facts TheaterForces<'a>,
        duty: &ConvoyDuty<'_>,
    ) -> impl Iterator<Item = &'a DetailedPortShipView> {
        forces.port_ships.iter().copied().filter(move |ship| {
            !self.assigned_ships.contains(&ship.ship_id)
                && self.is_suitable(&ship.unit_type_id, duty)
        })
    }

    /// The ships of [`Self::ships_for`] that lie in `port`, as many as one task force may have.
    fn ships_in_port(
        &self,
        forces: &'facts TheaterForces<'a>,
        port: HexId,
        duty: &ConvoyDuty<'_>,
    ) -> Vec<&'a ShipId> {
        let port_hex = self.situation.map.coord(port);
        self.ships_for(forces, duty)
            .filter(|ship| ship.port_hex == port_hex)
            .map(|ship| &ship.ship_id)
            .take(MAX_SHIPS_PER_FLEET)
            .collect()
    }
}
