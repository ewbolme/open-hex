//! What the bridge keeps of the fallback planners for one power turn (design §2.5.2).

use std::collections::BTreeMap;

use fog_of_war::FowView;
use scenario_schema::CommandNodeId;
use standard_ai::{StandingOrderSummary, TheaterDirectivePlan};

use crate::dto::standard_ai::{AiErrorDto, TheaterFallbackDto};

/// The one directive plan of a power turn with the view and the prior orders it was made with,
/// and each theater's result, so that a repeated call applies nothing twice.
#[derive(Debug)]
pub(crate) struct TurnFallbackPlans {
    /// The active side's view when the directive plan was made.
    pub(crate) view: FowView,
    /// The prior standing orders of the call that made the directive plan.
    pub(crate) prior_standing_orders: Option<StandingOrderSummary>,
    /// The directive plan that every theater of the turn uses, or why there is none.
    pub(crate) directive_plan: Result<TheaterDirectivePlan, AiErrorDto>,
    /// The results already given, by theater.
    pub(crate) theater_results: BTreeMap<CommandNodeId, TheaterFallbackDto>,
}
