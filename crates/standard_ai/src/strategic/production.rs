//! Rule 3: a production queue that is as long as the industry can work on.

use std::cmp::Reverse;

use economy_and_production::{MAX_PRODUCTION_IC_PER_ITEM_PER_TURN, MAX_PRODUCTION_QUEUE_LEN};
use sim_core::{CommandNodeId, EconomyAction, HexCoord};

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;
use crate::situation::war_status::major_nation;

use super::arrival::arrival_hex;
use super::cost::Cost;
use super::force_shares::ForceCounts;
use super::spending::Spending;
use super::theater_choice::theater_for;
use super::unit_catalogue::{ForceClass, UnitTypeFacts, unit_types_of_class};

/// Most items that one plan queues.
const MAX_PRODUCTION_CANDIDATES: usize = 24;

/// Force class that the power can build, with everything that does not change from item to item.
struct ProductionLine<'a> {
    /// Force class of the items.
    class: ForceClass,
    /// Types of the class, costliest first and ties by identifier.
    unit_types: Vec<UnitTypeFacts<'a>>,
    /// Hex at which finished items arrive.
    arrival: HexCoord,
    /// Theatre that they join.
    command_node_id: &'a CommandNodeId,
}

/// Queues the items that are missing from the production queue and pays their manpower and raw
/// materials. Each item is of the class furthest below its target share among those that can be
/// built; the list ends early when nothing more can be paid.
pub(super) fn fill_queue(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    spending: &mut Spending,
) -> Result<Vec<EconomyAction>, StandardAiError> {
    let missing_items = missing_queue_items(input, spending.production_capacity());
    if missing_items == 0 {
        return Ok(Vec::new());
    }
    let mut force_counts = ForceCounts::read(input)?;
    let mut production_lines = open_production_lines(input, situation);
    let mut orders = Vec::new();
    while orders.len() < missing_items {
        // The first class in the order ground, air, naval wins a tie.
        production_lines
            .sort_by_key(|line| (Reverse(force_counts.shortfall(line.class)), line.class));
        let affordable_order = production_lines
            .iter()
            .find_map(|line| Some((line, line.pay_for_item(spending)?)));
        let Some((line, unit_type)) = affordable_order else {
            break;
        };
        force_counts.add(line.class);
        orders.push(line.order(input, unit_type));
    }
    Ok(orders)
}

/// Counts the items to add: the queue holds one item for each full turn's work on an item that
/// `capacity` pays for, and one more to use up the rest.
fn missing_queue_items(input: &PlannerInput<'_>, capacity: i64) -> usize {
    let fully_paid_items = capacity.max(0) / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN;
    // A count that a `usize` cannot hold is more than the queue takes. The width of `usize` must not
    // decide the plan: on `wasm32` it has 32 bits and natively 64.
    let queue_length = usize::try_from(fully_paid_items)
        .map_or(MAX_PRODUCTION_QUEUE_LEN, |items| {
            items.saturating_add(1).min(MAX_PRODUCTION_QUEUE_LEN)
        });
    let queue = input
        .view
        .economy
        .production_queue
        .get(input.major_power_id);
    let queued_items = queue.map_or(0, Vec::len);
    queue_length
        .saturating_sub(queued_items)
        .min(MAX_PRODUCTION_CANDIDATES)
}

/// Lists the classes that have an arrival hex and a theatre with room.
fn open_production_lines<'a>(
    input: &PlannerInput<'a>,
    situation: &PowerSituation<'a>,
) -> Vec<ProductionLine<'a>> {
    [ForceClass::Ground, ForceClass::Air, ForceClass::Naval]
        .into_iter()
        .filter_map(|class| {
            let mut unit_types = unit_types_of_class(input.scenario, class);
            unit_types.sort_by_key(|unit_type| {
                (Reverse(unit_type.capacity_cost), unit_type.unit_type_id)
            });
            let arrival = arrival_hex(input, situation, class)?;
            Some(ProductionLine {
                class,
                unit_types,
                arrival,
                command_node_id: theater_for(situation, class, arrival)?,
            })
        })
        .collect()
}

impl<'a> ProductionLine<'a> {
    /// Pays for an item of the costliest type that the power can still afford and returns the type.
    fn pay_for_item(&self, spending: &mut Spending) -> Option<&UnitTypeFacts<'a>> {
        let mut unit_types = self.unit_types.iter();
        unit_types.find(|unit_type| spending.try_pay(&Cost::of_order(unit_type)))
    }

    /// Builds the order for one item of `unit_type`, which will belong to the power itself.
    fn order(&self, input: &PlannerInput<'_>, unit_type: &UnitTypeFacts<'_>) -> EconomyAction {
        EconomyAction::QueueProduction {
            unit_type_id: unit_type.unit_type_id.clone(),
            target_hex: self.arrival,
            command_node_id: self.command_node_id.clone(),
            owner_nation: major_nation(input.major_power_id),
        }
    }
}
