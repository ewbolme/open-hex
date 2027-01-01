//! Air orders of one theatre (design §2.3.2, Air): every wing gets one order each turn, because
//! directives lapse at the owner's next turn.

mod wing_order;
mod wing_targets;

use sim_core::HexCoord;
use tactical_executor::{AirWingObjective, MAX_PLAN_OBJECTIVES};

use crate::directives::TheaterDirective;
use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::{PowerSituation, TheaterSituation};

use self::wing_order::WingStation;
use self::wing_targets::WingTargets;

/// Orders of the air wings of one theatre.
#[derive(Debug, Default)]
pub(crate) struct AirOrders {
    /// One directive per wing in identifier order, at most `tactical_executor::MAX_PLAN_OBJECTIVES`.
    pub(crate) directives: Vec<AirWingObjective>,
    /// Wings beyond that cap.
    pub(crate) units_without_orders: u32,
}

/// Plans the air wings of `theater`. Without directives the plan of the theatre has no air part.
///
/// `national_focus` is the target of a theatre without ground units.
///
/// # Errors
///
/// Returns an error when the scenario does not define the type or the refit tier of a wing.
pub(crate) fn plan_air_orders(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'_>,
    directive: &TheaterDirective,
    national_focus: Option<HexCoord>,
) -> Result<AirOrders, StandardAiError> {
    let wings = &theater.forces.air_wings;
    if wings.is_empty() {
        return Ok(AirOrders::default());
    }
    // A power at peace has no targets to look for.
    let targets = situation
        .war
        .is_at_war()
        .then(|| WingTargets::find(situation, theater, directive.posture, national_focus));
    let directives = wings
        .iter()
        .take(MAX_PLAN_OBJECTIVES)
        .map(|wing| {
            let station = WingStation::read(input.scenario, wing)?;
            Ok(match &targets {
                Some(targets) => station.wartime_order(targets),
                None => station.stand_down(),
            })
        })
        .collect::<Result<Vec<AirWingObjective>, StandardAiError>>()?;
    let wings_left_out = wings.len().saturating_sub(directives.len());
    Ok(AirOrders {
        directives,
        units_without_orders: u32::try_from(wings_left_out).unwrap_or(u32::MAX),
    })
}
