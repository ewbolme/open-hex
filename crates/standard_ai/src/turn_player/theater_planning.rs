//! Plans of all theatres of one power turn, made on one view before any of them acts.

use crate::directives::{TheaterDirective, plan_theater_directives_with};
use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;
use crate::standing_orders::StandingOrderSummary;
use crate::theater::{TheaterOrders, plan_theater_with};

/// One theatre with the orders it is to carry out.
pub(super) struct PlannedTheater {
    /// Directive that the orders follow.
    pub(super) directive: TheaterDirective,
    /// Garrison actions and plan.
    pub(super) orders: TheaterOrders,
}

/// Everything that was decided for the theatres of one power turn.
pub(super) struct TheaterTurn {
    /// The theatres in the order in which they act.
    pub(super) planned_theaters: Vec<PlannedTheater>,
    /// Standing orders of the turn.
    pub(super) standing_orders: StandingOrderSummary,
    /// Whether the power is at war with a hostile hex in reach of a theatre.
    pub(super) land_contact: bool,
    /// Units that the executor's caps leave without an order.
    pub(super) units_without_orders: u32,
}

/// Plans the directives and, unless `match_ended`, the orders of every theatre.
///
/// The situation is read from the view once and shared by all theatres, because reading it searches
/// the whole map.
pub(super) fn plan_theaters(
    input: &PlannerInput<'_>,
    match_ended: bool,
) -> Result<TheaterTurn, StandardAiError> {
    let situation = PowerSituation::read(input)?;
    let directive_plan = plan_theater_directives_with(input, &situation)?;
    let mut theater_turn = TheaterTurn {
        planned_theaters: Vec::with_capacity(directive_plan.theater_directives.len()),
        standing_orders: directive_plan.standing_orders,
        land_contact: situation.has_land_contact(),
        units_without_orders: 0,
    };
    if match_ended {
        return Ok(theater_turn);
    }
    for directive in in_order_of_action(directive_plan.theater_directives) {
        let counted_orders =
            plan_theater_with(input, &situation, &directive, directive_plan.national_focus)?;
        theater_turn.units_without_orders = theater_turn
            .units_without_orders
            .saturating_add(counted_orders.units_without_orders);
        theater_turn.planned_theaters.push(PlannedTheater {
            directive,
            orders: counted_orders.orders,
        });
    }
    Ok(theater_turn)
}

/// Sorts the theatres by priority and then by command-node identifier.
fn in_order_of_action(mut directives: Vec<TheaterDirective>) -> Vec<TheaterDirective> {
    directives.sort_by(|first, second| {
        (first.priority, &first.theater_command_id)
            .cmp(&(second.priority, &second.theater_command_id))
    });
    directives
}
