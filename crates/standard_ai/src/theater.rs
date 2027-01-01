//! Theatre planner: the ground, air and naval orders of one theatre.

mod air_orders;
mod ground_orders;
mod naval_orders;
mod plan_bundle;

use serde::{Deserialize, Serialize};
use sim_core::{HexCoord, TurnAction};
use tactical_executor::TheaterPlanBundle;

use crate::directives::TheaterDirective;
use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;

use self::air_orders::plan_air_orders;
use self::ground_orders::{entrench_garrisons, plan_ground_orders};
use self::naval_orders::plan_naval_orders;
use self::plan_bundle::{DomainOrders, bundle_orders};

/// Orders of one theatre for one turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterOrders {
    /// Plan for the tactical executor, or `None` when the executor's hold fallback covers the
    /// theatre.
    pub plan: Option<TheaterPlanBundle>,
    /// One entrench action per garrison that can still entrench this turn. The caller validates and
    /// applies them before it executes `plan`.
    pub garrison_actions: Vec<TurnAction>,
}

/// Orders of one theatre with the number of units that the caps of the executor left out.
#[derive(Debug)]
pub(crate) struct CountedTheaterOrders {
    /// The orders.
    pub(crate) orders: TheaterOrders,
    /// Ground units, air wings and task forces that got no order because a plan was full.
    pub(crate) units_without_orders: u32,
}

/// Plans the theatre that `directive` names, following the posture it gives.
///
/// `national_focus` is [`crate::TheaterDirectivePlan::national_focus`], or `None` when the caller
/// holds none. Only the air orders of a theatre without ground units use it.
///
/// # Errors
///
/// Returns [`StandardAiError`] when the power is not the view's active power, when `directive` names
/// no theatre of the power, when the view does not fit the scenario or when a calculation overflows.
pub fn plan_theater(
    input: &PlannerInput<'_>,
    directive: &TheaterDirective,
    national_focus: Option<HexCoord>,
) -> Result<TheaterOrders, StandardAiError> {
    let situation = PowerSituation::read(input)?;
    Ok(plan_theater_with(input, &situation, directive, national_focus)?.orders)
}

/// Plans as [`plan_theater`] does from a situation that was already read from `input`, and counts
/// the units left without an order.
pub(crate) fn plan_theater_with(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    directive: &TheaterDirective,
    national_focus: Option<HexCoord>,
) -> Result<CountedTheaterOrders, StandardAiError> {
    let theater = situation.theater(&directive.theater_command_id)?;
    let domain_orders = DomainOrders {
        ground: plan_ground_orders(input, situation, theater, directive.posture),
        air: plan_air_orders(input, situation, theater, directive, national_focus)?,
        naval: plan_naval_orders(input, situation, theater),
    };
    Ok(CountedTheaterOrders {
        units_without_orders: domain_orders.units_without_orders(),
        orders: TheaterOrders {
            plan: bundle_orders(input, theater, directive, domain_orders),
            garrison_actions: entrench_garrisons(theater),
        },
    })
}
