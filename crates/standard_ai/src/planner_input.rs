//! Everything a planner may read.

use fog_of_war::FowView;
use sim_core::{MajorPowerId, RoleTopology, StaticScenario};

use crate::standing_orders::StandingOrderSummary;

/// Borrowed input of every planner; equal inputs give equal plans.
#[derive(Debug, Clone, Copy)]
pub struct PlannerInput<'a> {
    /// View of the power's side. In the strategic stage, pass the engine's Stage 2 validation view
    /// (`Stage2ValidationView::as_fow_view`), because the ordinary view is frozen at turn start.
    pub view: &'a FowView,
    /// Map, unit catalogue, economy rules and events.
    pub scenario: &'a StaticScenario,
    /// Staff roles and command tree.
    pub role_topology: &'a RoleTopology,
    /// Power to plan for; must be the active power of `view`.
    pub major_power_id: &'a MajorPowerId,
    /// Seed of the AI's random streams.
    pub match_seed: u64,
    /// High Command orders that may bind posture and priority, if the caller has any.
    pub prior_standing_orders: Option<&'a StandingOrderSummary>,
}
