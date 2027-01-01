//! Strategic planner: decision answers and the spending of the economy.

mod arrival;
mod cost;
mod decisions;
mod force_shares;
mod industry;
mod maintenance;
mod production;
mod refit;
mod research;
mod spending;
mod technology;
mod theater_choice;
mod unit_catalogue;
mod upkeep;

use serde::{Deserialize, Serialize};
use sim_core::{EconomyAction, TurnAction};

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;

use self::maintenance::{MaintainableForce, maintainable_forces};
use self::spending::Spending;

/// Most candidates of one plan. Decision answers come first and may fill it alone.
const MAX_CANDIDATES: usize = 64;

/// Actions proposed for the strategic part of a power turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategicTurnPlan {
    /// At most 64 candidates in the order to apply them: decision answers first, then economy
    /// actions. The engine has not validated them.
    pub candidates: Vec<TurnAction>,
}

/// Proposes decision answers and economy actions for the power of `input`.
///
/// The caller validates each candidate against the engine and drops those it refuses.
///
/// # Errors
///
/// Returns [`StandardAiError`] when the power is not the view's active power, when the view does not
/// fit the scenario or when a calculation overflows.
pub fn plan_strategic_turn(input: &PlannerInput<'_>) -> Result<StrategicTurnPlan, StandardAiError> {
    let situation = PowerSituation::read(input)?;
    let economy_actions = plan_economy(input, &situation)?;
    let candidates = decisions::default_answers(input)
        .map(|action| TurnAction::Campaign { action })
        .chain(
            economy_actions
                .into_iter()
                .map(|action| TurnAction::Economy { action }),
        )
        .take(MAX_CANDIDATES)
        .collect();
    Ok(StrategicTurnPlan { candidates })
}

/// Spends the economy by rules 2 to 6 and lists the actions in the order of the rules.
///
/// The rules are not planned in that order. Research comes first, because its share of the capacity
/// is fixed and upkeep could otherwise use it up. Production comes last, because its queue is sized
/// from the capacity that all other rules leave.
fn plan_economy(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
) -> Result<Vec<EconomyAction>, StandardAiError> {
    let mut spending = Spending::read(input, situation.war.is_at_war())?;
    let forces = maintainable_forces(input, situation)?;

    let research = research::invest(input, &mut spending)?;
    let restored_forces = upkeep::choose_forces(&forces, &mut spending)?;
    let industry = industry::expand(input, situation, &mut spending);
    let refits = refit::choose_forces(input, situation, &forces, &restored_forces, &mut spending);
    let production = production::fill_queue(input, situation, &mut spending)?;

    let upkeep = restored_forces
        .into_iter()
        .map(MaintainableForce::restore_action);
    Ok(upkeep
        .chain(production)
        .chain(research)
        .chain(industry)
        .chain(refits.into_iter().map(MaintainableForce::refit_action))
        .collect())
}
