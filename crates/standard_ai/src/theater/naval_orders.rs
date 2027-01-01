//! Sea orders of one theatre (design §2.3.2, Sea): its share of the convoy duties of the power.

mod convoy_duties;
mod duty_roster;
mod task_force_order;

use sim_core::HexCoord;
use tactical_executor::{MAX_PLAN_OBJECTIVES, NavalObjective};

use crate::directives::TheaterDirective;
use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::{PowerSituation, TheaterSituation};

use self::duty_roster::hand_out_duties;

/// Orders of the task forces and port ships of one theatre.
#[derive(Debug, Default)]
pub(crate) struct NavalOrders {
    /// Missions, at most `tactical_executor::MAX_PLAN_OBJECTIVES`.
    pub(crate) missions: Vec<NavalObjective>,
    /// Task forces with a duty beyond that cap.
    pub(crate) units_without_orders: u32,
}

/// Plans the ships of `theater`. Without missions the plan of the theatre has no naval part.
///
/// The duties of the whole power are handed out in every call, so that all theatres agree on who
/// has which duty. The sea rules ignore `national_focus`; it is passed so that all domains are
/// called alike.
pub(crate) fn plan_naval_orders(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'_>,
    _directive: &TheaterDirective,
    _national_focus: Option<HexCoord>,
) -> Result<NavalOrders, StandardAiError> {
    let has_ships = !theater.forces.task_forces.is_empty() || !theater.forces.port_ships.is_empty();
    if !situation.war.is_at_war() || !has_ships {
        return Ok(NavalOrders::default());
    }
    let mut missions: Vec<NavalObjective> = hand_out_duties(input, situation)
        .into_iter()
        .filter(|order| order.command_node_id == theater.forces.command_node_id)
        .map(|order| order.objective)
        .collect();
    let missions_left_out = missions.len().saturating_sub(MAX_PLAN_OBJECTIVES);
    missions.truncate(MAX_PLAN_OBJECTIVES);
    Ok(NavalOrders {
        missions,
        units_without_orders: u32::try_from(missions_left_out).unwrap_or(u32::MAX),
    })
}
