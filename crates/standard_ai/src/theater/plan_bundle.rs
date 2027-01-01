//! Assembly of the executor's plan bundle from the orders of the three domains.

use tactical_executor::{
    AirDirectivePlan, NavalMissionPlan, OperationalPlan, OperationalPosture, TheaterPlanBundle,
};

use crate::directives::TheaterDirective;
use crate::planner_input::PlannerInput;
use crate::situation::TheaterSituation;

use super::air_orders::AirOrders;
use super::ground_orders::GroundOrders;
use super::naval_orders::NavalOrders;

/// Orders of one theatre by domain.
pub(super) struct DomainOrders {
    /// Ground objectives.
    pub(super) ground: GroundOrders,
    /// Air directives.
    pub(super) air: AirOrders,
    /// Naval missions.
    pub(super) naval: NavalOrders,
}

impl DomainOrders {
    /// Number of units of all domains that got no order because a plan was full.
    pub(super) fn units_without_orders(&self) -> u32 {
        self.ground
            .units_without_orders
            .saturating_add(self.air.units_without_orders)
            .saturating_add(self.naval.units_without_orders)
    }
}

/// Addresses the orders to the theatre, its commander and the round. Returns `None` when no domain
/// has an order, so that the executor's hold fallback covers the theatre.
pub(super) fn bundle_orders(
    input: &PlannerInput<'_>,
    theater: &TheaterSituation<'_>,
    directive: &TheaterDirective,
    orders: DomainOrders,
) -> Option<TheaterPlanBundle> {
    let air = (!orders.air.directives.is_empty()).then(|| AirDirectivePlan {
        major_power_id: input.major_power_id.clone(),
        theater_command_id: directive.theater_command_id.clone(),
        role_id: directive.role_id.clone(),
        turn: input.view.turn,
        directives: orders.air.directives,
        notes: None,
    });
    let naval = (!orders.naval.missions.is_empty()).then(|| NavalMissionPlan {
        major_power_id: input.major_power_id.clone(),
        theater_command_id: directive.theater_command_id.clone(),
        role_id: directive.role_id.clone(),
        turn: input.view.turn,
        missions: orders.naval.missions,
        notes: None,
    });
    let has_ground_objectives = !orders.ground.objectives.is_empty();
    if !has_ground_objectives && air.is_none() && naval.is_none() {
        return None;
    }
    // In a bundle the executor leaves ground units idle when the ground plan is absent, so units
    // that only hold need a plan that says so.
    let posture = if has_ground_objectives {
        directive.posture
    } else {
        OperationalPosture::Hold
    };
    let operational = (!theater.forces.ground_units.is_empty()).then(|| OperationalPlan {
        major_power_id: input.major_power_id.clone(),
        theater_command_id: directive.theater_command_id.clone(),
        role_id: directive.role_id.clone(),
        turn: input.view.turn,
        posture,
        objectives: orders.ground.objectives,
        notes: None,
    });
    Some(TheaterPlanBundle {
        operational,
        air,
        naval,
    })
}
