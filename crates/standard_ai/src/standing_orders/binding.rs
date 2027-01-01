//! Which orders of a prior summary bind the planned power this turn.

use std::collections::BTreeMap;

use sim_core::CommandNodeId;
use tactical_executor::OperationalPosture;

use crate::planner_input::PlannerInput;
use crate::tuning::HIGH_COMMAND_BINDING_ROUNDS;

use super::{MAX_SUMMARY_ENTRIES, StandingOrderSource, StandingOrderSummary};

/// Lowest and highest priority of a sound entry.
const VALID_PRIORITIES: std::ops::RangeInclusive<u8> = 1..=5;

/// Posture and priority that High Command gives a theatre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BindingOrder {
    /// Posture the theatre takes while the power is at war.
    pub(crate) posture: OperationalPosture,
    /// Priority that replaces the computed one.
    pub(crate) priority: u8,
}

/// Reads the binding orders by command node. The result is empty when the caller passed no summary
/// or one that does not bind; unsound entries are left out and nothing is an error. An entry may name
/// a node that is no theatre of the power. Of several entries for one node the first counts.
pub(crate) fn binding_orders<'a>(
    input: &PlannerInput<'a>,
) -> BTreeMap<&'a CommandNodeId, BindingOrder> {
    let mut orders = BTreeMap::new();
    let prior_summary = input.prior_standing_orders;
    let Some(summary) = prior_summary.filter(|summary| is_in_force(input, summary)) else {
        return orders;
    };
    for entry in summary.theater_directives.iter().take(MAX_SUMMARY_ENTRIES) {
        if VALID_PRIORITIES.contains(&entry.priority) {
            orders
                .entry(&entry.theater_command_id)
                .or_insert(BindingOrder {
                    posture: entry.posture_guidance,
                    priority: entry.priority,
                });
        }
    }
    orders
}

/// Tells whether `summary` is of High Command, for the planned power and recent enough to bind.
fn is_in_force(input: &PlannerInput<'_>, summary: &StandingOrderSummary) -> bool {
    let age = input.view.turn.checked_sub(summary.turn);
    summary.source == StandingOrderSource::HighCommand
        && summary.major_power_id == *input.major_power_id
        && age.is_some_and(|rounds| rounds <= HIGH_COMMAND_BINDING_ROUNDS)
}
